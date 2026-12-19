#!/usr/bin/env python3
"""Fuzzes `fledge lsp`: sessions over stdio that open changed programs of the repository and ask for hover,
definition, completion, symbols, formatting and code actions at any position (also past the end of a line, inside
a character of several bytes), with a few broken messages among them.

A finding: the server dies, panics (it answers -32603, or prints `panicked at`), or gives no answer in 20 s.
The messages of the session up to the finding are saved in OUT/findings/<kind>-<hash>.jsonl; replay one with
`lspfuzz.py --replay FILE`.

Usage: tools/difffuzz/lspfuzz.py [--hours H] [--seed N] [--out DIR] [--fledge PATH]
"""
import argparse
import hashlib
import json
import os
import queue
import random
import re
import subprocess
import sys
import tempfile
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import clock  # noqa: E402
import parsefuzz  # noqa: E402

ROOT = parsefuzz.ROOT
WAIT = 20
ASKS = ["textDocument/hover", "textDocument/definition", "textDocument/completion", "textDocument/documentSymbol",
        "textDocument/formatting", "textDocument/codeAction"]


class Server:
    def __init__(self, fledge, cwd):
        self.err = tempfile.TemporaryFile()
        env = dict(os.environ)
        for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL", "ANTHROPIC_API_KEY", "OPENAI_API_KEY"):
            env.pop(k, None)
        self.p = subprocess.Popen([fledge, "lsp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.err, cwd=cwd, env=env)
        self.q = queue.Queue()
        self.sent = []
        threading.Thread(target=self.reader, daemon=True).start()

    def reader(self):
        out = self.p.stdout
        while True:
            n = None
            while True:
                line = out.readline()
                if not line:
                    self.q.put(None)
                    return
                line = line.strip()
                if not line:
                    break
                if line.lower().startswith(b"content-length:"):
                    n = int(line.split(b":")[1])
            if n is None:
                continue
            body = out.read(n)
            try:
                self.q.put(json.loads(body))
            except ValueError:
                self.q.put({"bad json": body.decode("utf-8", "replace")})

    def raw(self, body: bytes):
        self.sent.append(body.decode("utf-8", "replace"))
        try:
            self.p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
            self.p.stdin.flush()
        except (BrokenPipeError, OSError):
            pass

    def send(self, m):
        self.raw(json.dumps(m).encode())

    def wait(self, id_):
        """The answer to request id_, or 'dead' or 'hang'."""
        end = clock.active() + WAIT
        while clock.active() < end:
            try:
                m = self.q.get(timeout=0.5)
            except queue.Empty:
                if self.p.poll() is not None:
                    return "dead"
                continue
            if m is None:
                return "dead"
            if m.get("id") == id_ and "method" not in m:
                return m
        return "hang"

    def stderr(self):
        self.err.seek(0)
        return self.err.read().decode("utf-8", "replace")

    def close(self):
        try:
            self.send({"jsonrpc": "2.0", "id": 999999, "method": "shutdown"})
            self.send({"jsonrpc": "2.0", "method": "exit"})
            self.p.stdin.close()
            self.p.wait(timeout=5)
        except Exception:
            self.p.kill()
            self.p.wait()


def position(r, text):
    lines = text.split("\n")
    ln = r.randint(0, len(lines) + 1) if r.random() < 0.1 else r.randrange(len(lines))
    line = lines[ln] if ln < len(lines) else ""
    # UTF-16 units, as LSP counts; sometimes past the end
    units = len(line.encode("utf-16-le")) // 2
    ch = r.randint(0, units + 3) if r.random() < 0.15 else r.randint(0, max(units, 0))
    return {"line": ln, "character": ch}


def session(r, fledge, pool, cwd, out):
    """One server, a few documents; returns (kind, detail, server) for a finding, else None."""
    s = Server(fledge, cwd)
    ids = [0]

    def ask(method, params):
        ids[0] += 1
        s.send({"jsonrpc": "2.0", "id": ids[0], "method": method, "params": params})
        return s.wait(ids[0])

    def judge(a, what):
        if a in ("dead", "hang"):
            return (a, what)
        if isinstance(a, dict) and a.get("error", {}).get("code") == -32603:
            return ("panic", what)
        if "panicked at" in s.stderr():
            return ("panic", what)
        return None

    a = ask("initialize", {"processId": None, "rootUri": "file://" + cwd, "capabilities": {}})
    if judge(a, "initialize"):
        return judge(a, "initialize") + (s,)
    s.send({"jsonrpc": "2.0", "method": "initialized", "params": {}})
    count = 0
    for k in range(r.randint(1, 6)):
        src = r.choice(pool)
        if r.random() < 0.7:
            src = parsefuzz.mutate(r, src, pool)
        text = src.decode("utf-8", "replace")
        uri = f"file://{cwd}/d{k}.fdg" if r.random() < 0.9 else r.choice(["untitled:x", "file:///", "x", f"file://{cwd}/%ZZ.fdg"])
        version = 1
        s.send({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "languageId": "fledge", "version": version, "text": text}}})
        for _ in range(r.randint(2, 12)):
            c = r.random()
            if c < 0.15:
                src = parsefuzz.mutate(r, src, pool)
                text = src.decode("utf-8", "replace")
                version += 1
                s.send({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]}})
                continue
            if c < 0.2:
                s.send({"jsonrpc": "2.0", "method": r.choice(["textDocument/didSave", "workspace/didChangeWatchedFiles"]), "params": {"textDocument": {"uri": uri}}})
                continue
            if c < 0.25:
                # broken messages: no params, wrong types, not JSON
                bad = r.choice([b"{", b"[]", b"null", b'{"jsonrpc":"2.0","id":"x","method":"textDocument/hover"}',
                                json.dumps({"jsonrpc": "2.0", "id": 77, "method": r.choice(ASKS), "params": {"textDocument": {"uri": uri}, "position": {"line": -1, "character": "a"}, "range": {"start": 5, "end": None}}}).encode(),
                                json.dumps({"jsonrpc": "2.0", "id": 78, "method": r.choice(ASKS), "params": {"textDocument": {"uri": uri}, "position": {"line": 1e300, "character": -1e300}}}).encode()])
                s.raw(bad)
                continue
            m = r.choice(ASKS)
            p = {"textDocument": {"uri": uri}}
            if m == "textDocument/codeAction":
                a0, a1 = position(r, text), position(r, text)
                p["range"] = {"start": a0, "end": a1}
                p["context"] = {"diagnostics": [], "only": r.choice([[], ["quickfix"], ["source"], ["refactor"]])}
            elif m == "textDocument/formatting":
                p["options"] = {"tabSize": 4, "insertSpaces": False}
            elif m != "textDocument/documentSymbol":
                p["position"] = position(r, text)
            f = judge(ask(m, p), m)
            count += 1
            if f:
                return f + (s,)
        if r.random() < 0.5:
            s.send({"jsonrpc": "2.0", "method": "textDocument/didClose", "params": {"textDocument": {"uri": uri}}})
    f = judge(ask("textDocument/documentSymbol", {"textDocument": {"uri": f"file://{cwd}/d0.fdg"}}), "last")
    if f:
        return f + (s,)
    s.close()
    out["asks"] += count
    return None


def replay(fledge, path):
    with tempfile.TemporaryDirectory() as cwd:
        s = Server(fledge, cwd)
        for line in open(path, encoding="utf-8"):
            s.raw(json.loads(line).encode())
        time.sleep(3)
        s.close()
        err = s.stderr()
        print(err[-3000:], end="")
        return 1 if "panicked at" in err or s.p.returncode not in (0, None) else 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hours", type=float, default=1.0)
    ap.add_argument("--active", action="store_true", help="--hours is active time (see clock.py), not wall-clock time")
    ap.add_argument("--seed", type=int, default=int(time.time()))
    ap.add_argument("--out", default=os.path.join(ROOT, "target", "lspfuzz"))
    ap.add_argument("--fledge", default=os.path.join(ROOT, "target", "release", "fledge"))
    ap.add_argument("--replay")
    a = ap.parse_args()
    a.fledge = os.path.abspath(a.fledge)
    if a.replay:
        sys.exit(replay(a.fledge, a.replay))
    os.makedirs(os.path.join(a.out, "findings"), exist_ok=True)
    r = random.Random(a.seed)
    pool = parsefuzz.corpus()
    t0 = time.time()
    clock.start()
    st = {"worker": "lsp", "inputs": 0, "asks": 0, "findings": 0, "start": t0}
    last = 0
    with tempfile.TemporaryDirectory() as cwd:
        while clock.goes_on(a.hours, not a.active, t0):
            res = session(r, a.fledge, pool, cwd, st)
            st["inputs"] += 1
            if res:
                kind, what, s = res
                err = s.stderr()
                s.p.kill()
                s.p.wait()
                line = next((l for l in err.splitlines() if "panicked at" in l), what)
                line = re.sub(r"\(\d+\)", "", line)  # the thread's number, else each panic is a new one
                h = hashlib.sha1(line.encode()).hexdigest()[:10]
                base = os.path.join(a.out, "findings", f"{kind}-{h}")
                if not os.path.exists(base + ".jsonl"):
                    st["findings"] += 1
                    with open(base + ".jsonl", "w", encoding="utf-8") as f:
                        for m in s.sent:
                            f.write(json.dumps(m) + "\n")
                    with open(base + ".txt", "w", encoding="utf-8") as f:
                        f.write(f"{kind} at {what}\n{err[-4000:]}")
            if time.time() - last > 60:
                last = time.time()
                with open(os.path.join(a.out, "stats.jsonl"), "a") as f:
                    f.write(json.dumps(dict(st, now=time.time(), seconds=clock.active())) + "\n")
    with open(os.path.join(a.out, "stats.jsonl"), "a") as f:
        f.write(json.dumps(dict(st, now=time.time(), seconds=clock.active())) + "\n")
    print(f"lsp: {st['inputs']} sessions, {st['asks']} requests, {st['findings']} findings")


if __name__ == "__main__":
    main()
