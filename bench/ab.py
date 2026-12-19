#!/usr/bin/env python3
"""Compares two builds of the compiler on the main programs and modules, to find slowdowns between two commits.

Usage: bench/ab.py OLD NEW [--runs N] [--only NAME,...] [--data DIR]
OLD, NEW: directories with `fledge` and `libfledge.a` of each build (a copy of target/release after the build).

Both builds run the same programs, those of this checkout, in alternating order: the ten programs in release, fast and
interpreter mode, json too, regex, terminal, image, collections and C calls in release and fast, and the start-up of `run` and `shader`.
For each it prints the best time and the lowest count of instructions. The count hardly depends on the load of the
machine, so a row is reported (SLOWER, exit code 1) when the instructions grow by more than 3%, or when the time
does in both of two rounds. The outputs must be the same, and every run must succeed. macOS only (/usr/bin/time -l).
"""
import argparse, os, re, resource, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
LIMIT = 1.03
TEN = ["fib", "sieve", "matmul", "nbody", "collatz", "words", "trees", "sort", "text", "pipeline"]
a = argparse.ArgumentParser(); a.add_argument("old"); a.add_argument("new"); a.add_argument("--runs", type=int, default=5)
a.add_argument("--only", default=""); a.add_argument("--data", default="", help="inputs of the regex, image and json rows, in rx, img and json (see gen.* in bench/modules); without it they are left out")
o = a.parse_args()
FLEDGE = {"old": os.path.abspath(o.old) + "/fledge", "new": os.path.abspath(o.new) + "/fledge"}
TMP = tempfile.mkdtemp(prefix="ab-")
prog = lambda n: f"{HERE}/{n}/{n}.fdg"
mod = lambda p: f"{HERE}/modules/{p}.fdg"

# name, source, arguments, modes
ROWS = [(n, prog(n), [], "rfi") for n in TEN]
ROWS += [("terminal style", mod("terminal/term"), ["style", "1000000"], "rf"), ("terminal progress", mod("terminal/term"), ["progress", "1000000"], "rf"),
         ("c text", mod("c/calls"), ["text", "20000000"], "rf")]
ROWS += [("collections " + n, mod("collections/" + n), [], "rf") for n in ["lru", "heap", "deque", "sorted_map"]]
if o.data:
    d = os.path.abspath(o.data)
    ROWS += [("regex " + r, mod("regex/" + r), [d + "/rx"], "rf") for r in ["captures", "ignorecase", "ips", "replace"]]
    ROWS += [("image " + w, mod("image/img"), [w, d + "/img"], "rf") for w in ["png-read", "jpeg-read", "png-write"]]
    ROWS += [("json " + n, mod("json/" + n), [d + "/json"], "rfi") for n in ["parse", "read", "write"]]
ROWS += [("start run", f"{HERE}/hello/hello.fdg", [], "ji"), ("start shader", f"{HERE}/shaders/src/blur.fdg", [], "s")]
MODES = {"r": "release", "f": "fast", "i": "interpreter", "j": "run", "s": "shader"}

def command(v, src, args, m):
    if m == "i": return [FLEDGE[v], "run", "--interpret", src, *args]
    if m == "j": return [FLEDGE[v], "run", src, *args]
    if m == "s": return [FLEDGE[v], "shader", src, "--target", "msl", "-o", f"{TMP}/{v}.metal"]
    exe = f"{TMP}/{v}-{m}-" + re.sub(r"\W", "_", os.path.relpath(src, HERE))
    if not os.path.exists(exe):
        r = subprocess.run([FLEDGE[v], "build", *(["--release"] if m == "r" else []), src, "-o", exe], capture_output=True, text=True)
        if r.returncode: sys.exit(f"{v}: cannot build {src}: {r.stdout[:500]}{r.stderr[:500]}")
    return [exe, *args]

def measure(cmd):
    """seconds, instructions and output of one run"""
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    r = subprocess.run(["/usr/bin/time", "-l", *cmd], capture_output=True)
    u = resource.getrusage(resource.RUSAGE_CHILDREN)
    e = r.stderr.decode(errors="replace")
    if r.returncode: sys.exit(f"exit code {r.returncode}: {' '.join(cmd)}\n{e[:600]}")
    sec = u.ru_utime + u.ru_stime - before.ru_utime - before.ru_stime
    return sec, int(re.search(r"(\d+)\s+instructions retired", e)[1]), r.stdout

def compare(name, src, args, m, runs):
    cmds = {v: command(v, src, args, m) for v in FLEDGE}
    best, out = {v: (9e9, 9e18) for v in FLEDGE}, {}
    for i in range(runs):
        for v in (("old", "new") if i % 2 else ("new", "old")):
            t, n, out[v] = measure(cmds[v])
            best[v] = (min(best[v][0], t), min(best[v][1], n))
    return best, out["old"] == out["new"]

only, bad = [x for x in o.only.split(",") if x], []
print(f"load {os.getloadavg()[0]:.0f}; CPU seconds, best of {o.runs}, and instructions in millions: old, new")
for name, src, args, modes in ROWS:
    if only and name not in only: continue
    for m in modes:
        short = m in "js"
        b, same = compare(name, src, args, m, o.runs * (4 if short else 1))
        grow = lambda b, k: b["new"][k] / max(b["old"][k], 1e-9)
        # the time of short runs varies too much: these are judged by their instructions alone
        timed = not short and b["old"][0] >= 0.05
        slow = grow(b, 1) > LIMIT
        if not slow and timed and grow(b, 0) > LIMIT:
            b2, _ = compare(name, src, args, m, o.runs * 2)
            slow = grow(b2, 0) > LIMIT
            b = {v: (min(b[v][0], b2[v][0]), min(b[v][1], b2[v][1])) for v in b}
            slow = slow and grow(b, 0) > LIMIT
        note = ("  SLOWER" if slow else "") + ("" if same else "  OUTPUT DIFFERS")
        if note: bad.append(f"{name}, {MODES[m]}")
        print(f"{name:18} {MODES[m]:12} {b['old'][0]:8.4f} {b['new'][0]:8.4f} {100*grow(b,0)-100:+6.1f}%   {b['old'][1]/1e6:10.1f} {b['new'][1]/1e6:10.1f} {100*grow(b,1)-100:+6.1f}%{note}", flush=True)
subprocess.run(["rm", "-rf", TMP])
print("look at: " + "; ".join(bad) if bad else "no slowdown over 3%")
sys.exit(1 if bad else 0)
