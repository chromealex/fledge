#!/usr/bin/env python3
"""Compares two builds of the compiler on the main programs and modules, to find slowdowns between two commits.

Usage: bench/ab.py OLD NEW [--runs N] [--only NAME,...] [--data DIR]
OLD, NEW: directories with `fledge` and `libfledge.a` of each build (a copy of target/release after the build).

Both builds run the same programs, those of this checkout, in alternating order: the ten programs in release, fast and
interpreter mode, json too, regex, terminal, image, collections and C calls in release and fast, and the start-up of `run` and `shader`.
For each it prints the lowest CPU time, cycles and instructions. A row is reported (SLOWER, exit code 1) when the cycles grow
by more than 3% in both of two rounds, and for short runs (start-up) when the instructions do: these hardly depend on the
load of the machine, the cycles little. More instructions without more cycles are marked "more work", which is worth a look.
The outputs must be the same, and every run must succeed. macOS only (/usr/bin/time -l).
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
    count = lambda what: int(re.search(r"(\d+)\s+" + what, e)[1])
    return (sec, count("cycles elapsed"), count("instructions retired")), r.stdout

def compare(cmds, runs):
    """the lowest numbers of each build, and whether the outputs are the same"""
    best, out = {v: (9e18,) * 3 for v in FLEDGE}, {}
    for i in range(runs):
        for v in (("old", "new") if i % 2 else ("new", "old")):
            n, out[v] = measure(cmds[v])
            best[v] = tuple(map(min, best[v], n))
        if best["old"][0] > 2 and i == 1: break  # two runs are enough for the long ones
    return best, out["old"] == out["new"]

only, bad = [x for x in o.only.split(",") if x], []
print(f"load {os.getloadavg()[0]:.0f}; best of {o.runs}, old and new: CPU seconds, million cycles, million instructions")
for name, src, args, modes in ROWS:
    if only and name not in only: continue
    for m in modes:
        short = m == "s" or name.startswith("start")
        cmds = {v: command(v, src, args, m) for v in FLEDGE}
        b, same = compare(cmds, o.runs * (4 if short else 1))
        same = same or m == "s"  # prints the name of the file it writes
        grow = lambda b, k: b["new"][k] / max(b["old"][k], 1e-9)
        slow = grow(b, 2 if short else 1) > LIMIT
        if slow and not short:
            b2, _ = compare(cmds, o.runs * 2)
            slow = grow(b2, 1) > LIMIT
            b = {v: tuple(map(min, b[v], b2[v])) for v in b}
            slow = slow and grow(b, 1) > LIMIT
        note = ("  SLOWER" if slow else "  more work" if grow(b, 2) > LIMIT else "") + ("" if same else "  OUTPUT DIFFERS")
        if slow or not same: bad.append(f"{name}, {MODES[m]}")
        col = lambda k, f, d: f"{b['old'][k]/d:{f}} {b['new'][k]/d:{f}} {100*grow(b,k)-100:+6.1f}%"
        print(f"{name:22} {MODES[m]:12}{col(0, '8.4f', 1)} {col(1, '9.1f', 1e6)} {col(2, '9.1f', 1e6)}{note}", flush=True)
subprocess.run(["rm", "-rf", TMP])
print("look at: " + "; ".join(bad) if bad else "no slowdown over 3%")
sys.exit(1 if bad else 0)
