#!/usr/bin/env python3
"""Front-end fuzzer: mutated Fledge sources must never make `fledge check`, `fledge fmt --check` or
`fledge outline` panic, crash or hang. They may only report errors (exit code 0 or 1, JSON on stdout).

    parsefuzz.py [--hours 1] [--seed N] [--out DIR] [--fledge PATH]

The corpus is every .fdg of the repository (tests, examples, std, bench) and programs of gen.py.
Findings go to OUT/findings/<kind>-<hash>.fdg; statistics to OUT/stats.jsonl.
"""
import argparse
import glob
import hashlib
import json
import os
import random
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import gen  # noqa: E402

TOKENS = ["{", "}", "(", ")", "[", "]", "$\"", "@\"", "$@\"", "\"", "'", "\\", "{{", "}}", "=>", "->", "..", "?", "??", "!",
          "fn ", "let ", "var ", "struct ", "enum ", "match ", "if ", "else ", "for ", "in ", "while ", "return ", "break",
          "continue", "use ", "const ", "test ", "parallel ", "spawn ", "lock ", "extern fn ", "link ", "none", "fail(",
          "\n", "\t", " ", ",", ":", ".", "|", "&&", "||", "<<", ">>=", "0x", "0b", "1e", "_", "9999999999999999999999",
          "-", "~", "@compute(64) ", "[T]", "[T: ord]", "fn(int) -> int", "T?", "T!", "int!E", "#!/usr/bin/env fledge\n",
          "é", "😀", "\x00", "\r", "//", "/*", "chan[int]", "task[str]", "Pair[int, str]", "some(", "ok(", "err(", "_ =>",
          "mutex", "atomic", "vec3", "mat4", "f32", "u128", "i8", "@vertex ", "@fragment ", "uniform "]


def corpus():
    files = []
    for pat in ["tests/**/*.fdg", "examples/**/*.fdg", "std/*.fdg", "bench/**/*.fdg"]:
        files += glob.glob(os.path.join(ROOT, pat), recursive=True)
    out = []
    for f in files:
        try:
            b = open(f, "rb").read()
        except OSError:
            continue
        if len(b) < 200_000:
            out.append(b)
    return out


def mutate(r, data, pool):
    b = bytearray(data)
    for _ in range(r.randint(1, 8)):
        c = r.randint(0, 9)
        n = len(b)
        if c == 0 and n:
            i = r.randrange(n)
            b[i] = r.randrange(256)
        elif c == 1 and n:
            i = r.randrange(n)
            del b[i:i + r.randint(1, 40)]
        elif c == 2:
            i = r.randint(0, n)
            b[i:i] = r.choice(TOKENS).encode()
        elif c == 3 and n:
            i, j = sorted((r.randrange(n), r.randrange(n)))
            k = r.randint(0, n)
            b[k:k] = b[i:j][:400]
        elif c == 4:
            o = r.choice(pool)
            if o:
                i = r.randrange(len(o))
                k = r.randint(0, n)
                b[k:k] = o[i:i + r.randint(1, 300)]
        elif c == 5 and n:
            b = b[:r.randint(0, n)]
        elif c == 6 and n:
            # swap two lines
            lines = bytes(b).split(b"\n")
            if len(lines) > 2:
                i, j = r.randrange(len(lines)), r.randrange(len(lines))
                lines[i], lines[j] = lines[j], lines[i]
                b = bytearray(b"\n".join(lines))
        elif c == 7 and n:
            # change a number
            i = r.randrange(n)
            while i < n and not (48 <= b[i] <= 57):
                i += 1
            if i < n:
                b[i:i + 1] = r.choice([b"0", b"9999999999999999999", b"-1", b"2147483648", b"1e308", b"0x", b"1_", b"0.5"])
        elif c == 8 and n:
            # delete or add a tab: indentation and blocks
            i = r.randrange(n)
            if b[i:i + 1] == b"\t":
                del b[i]
            else:
                b[i:i] = b"\t"
        else:
            b[r.randint(0, n):r.randint(0, n)] = r.choice(TOKENS).encode() * r.randint(1, 50)
    return bytes(b)


def run(cmd, env, timeout=10):
    try:
        p = subprocess.run(cmd, capture_output=True, timeout=timeout, env=env)
        return p.returncode, p.stdout + p.stderr
    except subprocess.TimeoutExpired:
        return "timeout", b""


def bad(rc, out, ok):
    if rc == "timeout":
        return "hang"
    if rc == 2 and b'"code":"FDG0000","message":"cannot read' in out:
        return None  # not UTF-8
    if rc not in ok or b"panicked at" in out:
        return "panic" if b"panicked at" in out else f"exit{rc}"
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hours", type=float, default=1.0)
    ap.add_argument("--seed", type=int, default=int(time.time()))
    ap.add_argument("--out", default=os.path.join(ROOT, "target", "parsefuzz"))
    ap.add_argument("--fledge", default=os.path.join(ROOT, "target", "release", "fledge"))
    args = ap.parse_args()
    os.nice(10)
    f = os.path.abspath(args.fledge)
    os.makedirs(os.path.join(args.out, "findings"), exist_ok=True)
    r = random.Random(args.seed)
    pool = corpus()
    env = dict(os.environ, FLEDGE_CACHE="off")
    for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL"):
        env.pop(k, None)
    work = tempfile.mkdtemp(prefix="pfz-")
    p = os.path.join(work, "m.fdg")
    deadline = time.time() + args.hours * 3600
    stats = {"inputs": 0, "findings": 0, "start": time.time()}
    last = time.time()
    while time.time() < deadline:
        if r.random() < 0.1:
            base = gen.Gen(r.randrange(1 << 30), True).make().encode()
        else:
            base = r.choice(pool)
        data = mutate(r, base, pool)
        if r.random() < 0.9:
            # most inputs valid UTF-8: other bytes stop at reading the file (FDG0000)
            data = data.decode("utf-8", "ignore").encode()
        with open(p, "wb") as fh:
            fh.write(data)
        stats["inputs"] += 1
        for cmd, ok in (([f, "check", p], (0, 1)), ([f, "fmt", "--check", p], (0, 1, 2)), ([f, "outline", p], (0, 1, 2))):
            if cmd[1] != "check" and r.random() < 0.7:
                continue
            rc, out = run(cmd, env)
            kind = bad(rc, out, ok)
            if kind:
                h = hashlib.sha1(data).hexdigest()[:10]
                name = f"{cmd[1]}-{kind}-{h}"
                with open(os.path.join(args.out, "findings", name + ".fdg"), "wb") as fh:
                    fh.write(data)
                with open(os.path.join(args.out, "findings", name + ".txt"), "wb") as fh:
                    fh.write(out[-4000:])
                stats["findings"] += 1
        if time.time() - last > 60:
            with open(os.path.join(args.out, "stats.jsonl"), "a") as fh:
                fh.write(json.dumps(dict(stats, now=time.time(), seconds=time.time() - stats["start"])) + "\n")
            last = time.time()
    with open(os.path.join(args.out, "stats.jsonl"), "a") as fh:
        fh.write(json.dumps(dict(stats, now=time.time(), seconds=time.time() - stats["start"])) + "\n")


if __name__ == "__main__":
    main()
