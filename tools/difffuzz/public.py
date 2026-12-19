#!/usr/bin/env python3
"""Differential fuzzing seeded with the ports of the public benchmark suites (bench/public/tests.txt).

Each round takes a port, changes its numeric arguments (smaller sizes, edge values) or its standard input (cut,
bytes changed), runs it in every mode and compares exit code, output and error kind, as run.py does for
generated programs. A port must also give its expected output at its own arguments, once per port.

Usage: tools/difffuzz/public.py [--hours H] [--root DIR] [--out DIR] [--fledge PATH]
Exits 0 at once when bench/public/tests.txt does not exist.
"""
import argparse
import hashlib
import json
import os
import random
import re
import shutil
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import clock  # noqa: E402
import run  # noqa: E402

MODES = ["jit", "vm", "tree", "fast", "release", "noasm"]


def ports(root):
    path = os.path.join(root, "bench/public/tests.txt")
    if not os.path.exists(path):
        return []
    out = []
    for line in open(path, encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        f = [x.strip() for x in line.split("|")]
        out.append({"src": f[0], "args": f[1].split(), "stdin": None if f[2] == "-" else f[2], "want": f[3],
                    "full": len(f) > 4 and f[4] == "full"})
    return out


def run_modes(f, root, src, args, stdin, work):
    """Outcome per mode of bench/public/src with args and stdin (bytes)."""
    p = os.path.join(root, "bench/public", src)
    argv = [os.path.join(root, "bench/public", a[1:]) if a.startswith("@") else a for a in args]
    inp = os.path.join(work, "in")
    with open(inp, "wb") as fh:
        fh.write(stdin or b"")
    res = {}

    def go(cmd, env=None):
        with open(inp, "rb") as i:
            return run.outcome(*sh_in(cmd, i, env or run.fault_env()))
    bf, br = os.path.join(work, "bf"), os.path.join(work, "br")
    res["jit"] = go([f, "run", p] + argv)
    res["vm"] = go([f, "run", "--interpret", p] + argv)
    res["tree"] = go([f, "run", "--interpret", p] + argv, dict(run.fault_env(), FLEDGE_TREE="1"))
    rc, out, err = run.sh([f, "build", p, "-o", bf], timeout=120)
    res["fast"] = go([bf] + argv) if rc == 0 else ("build failed", (out + err)[-600:])
    rc, out, err = run.sh([f, "build", "--release", p, "-o", br], timeout=300)
    if rc == 0:
        res["release"] = go([br] + argv)
        res["noasm"] = go([br] + argv, dict(run.fault_env(), FLEDGE_NO_ASM="1"))
    else:
        res["release"] = res["noasm"] = ("build failed", (out + err)[-600:])
    return res


def sh_in(cmd, stdin, env=None):
    """run.sh with a standard input."""
    import subprocess
    real = subprocess.Popen

    def popen(*a, **k):
        k["stdin"] = stdin
        return real(*a, **k)
    subprocess.Popen = popen
    try:
        return run.sh(cmd, env=env)
    finally:
        subprocess.Popen = real


def mutate(r, port, root):
    args = list(port["args"])
    for i, a in enumerate(args):
        if re.fullmatch(r"\d+", a) and r.random() < 0.8:
            n = int(a)
            args[i] = str(r.choice([0, 1, 2, 3, r.randint(0, max(n, 1)), max(n // 2, 1), max(n // 10, 1)]))
    stdin = None
    if port["stdin"]:
        data = open(os.path.join(root, "bench/public", port["stdin"]), "rb").read()
        k = r.random()
        if k < 0.4:
            data = data[:r.randint(0, len(data))]
        elif k < 0.8 and data:
            data = bytearray(data[:r.randint(1, min(len(data), 20000))])
            for _ in range(r.randint(1, 8)):
                data[r.randrange(len(data))] = r.choice(b"ACGTacgtN>\n \x00\xff;")
            data = bytes(data)
        stdin = data
    return args, stdin


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hours", type=float, default=1)
    ap.add_argument("--active", action="store_true", help="--hours is active time (see clock.py), not wall-clock time")
    ap.add_argument("--seed", type=int, default=int(time.time()))
    ap.add_argument("--root", default=run.ROOT)
    ap.add_argument("--out", default=os.path.join(run.ROOT, "target/publicfuzz"))
    ap.add_argument("--fledge", default=os.path.join(run.ROOT, "target/release/fledge"))
    a = ap.parse_args()
    ps = [p for p in ports(a.root) if not p["full"]]
    if not ps:
        print("public: no bench/public/tests.txt, nothing to do")
        return
    os.makedirs(os.path.join(a.out, "findings"), exist_ok=True)
    r = random.Random(a.seed)
    work = tempfile.mkdtemp(prefix="pubfz-")
    t0 = time.time()
    clock.start()
    n = found = 0
    checked = set()
    try:
        while clock.goes_on(a.hours, not a.active, t0):
            port = r.choice(ps)
            orig = port["src"] not in checked
            if orig:
                checked.add(port["src"])
                args = port["args"]
                stdin = open(os.path.join(a.root, "bench/public", port["stdin"]), "rb").read() if port["stdin"] else None
            else:
                args, stdin = mutate(r, port, a.root)
            res = run_modes(a.fledge, a.root, port["src"], args, stdin, work)
            n += 1
            bad = run.differs(res)
            if bad and all(res[m] == ("timeout",) for m in bad):
                bad = []  # the interpreters on a big size
            if not bad and orig:
                want = open(os.path.join(a.root, "bench/public", port["want"]), "rb").read()
                if res["jit"][0] == 0 and res["jit"][1] != want:
                    bad = ["expected"]
            if bad:
                found += 1
                h = hashlib.sha1(json.dumps([port["src"], bad]).encode()).hexdigest()[:10]
                d = os.path.join(a.out, "findings", h)
                os.makedirs(d, exist_ok=True)
                k = len(os.listdir(d))
                with open(os.path.join(d, f"case{k}.txt"), "w") as fh:
                    fh.write(f"port: {port['src']}\nargs: {' '.join(args)}\ndiffers: {bad}\n")
                    for m, o in res.items():
                        fh.write(f"== {m}: {str(o)[:600]}\n")
                if stdin is not None:
                    open(os.path.join(d, f"case{k}.in"), "wb").write(stdin)
            with open(os.path.join(a.out, "stats.jsonl"), "a") as fh:
                fh.write(json.dumps({"worker": "public", "programs": n, "findings": found, "start": t0,
                                     "now": time.time(), "seconds": clock.active()}) + "\n")
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"public: {n} runs, {found} findings")


if __name__ == "__main__":
    main()
