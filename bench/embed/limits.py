#!/usr/bin/env python3
"""What the limits of embedded programs cost, on the ten interpreter benchmarks (bench/interp.py).

Columns, best of --runs, in seconds; runs of all columns take turns, so load hits them alike:
  run before / run now   `fledge run --interpret` of an older fledge (--old DIR) and of this one: limits off
  embed before           main() through libfledge of the older build (limits/off: same code path)
  embed off / embed on   main() through this libfledge, without limits and with memory, steps and time limits
                         on (none reached)
Usage: bench/embed/limits.py --old DIR [--runs 3] [--only fib,sieve]   DIR has fledge and libfledge.a of the build to compare with.
"""
import argparse, os, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..")
BENCH = ["fib", "sieve", "matmul", "nbody", "collatz", "words", "trees", "sort", "text", "pipeline"]
a = argparse.ArgumentParser()
a.add_argument("--old", required=True)
a.add_argument("--runs", type=int, default=3)
a.add_argument("--only", help="comma-separated programs")
o = a.parse_args()

tmp = tempfile.mkdtemp()
libs = ["-lm"] + (["-lpthread", "-ldl"] if sys.platform.startswith("linux") else [])
new, old = os.path.join(tmp, "new"), os.path.join(tmp, "old")
inc = ["-I", os.path.join(ROOT, "include")]
subprocess.run(["cc", "-O2", *inc, os.path.join(HERE, "limits.c"), os.path.join(ROOT, "target/release/libfledge.a"), *libs, "-o", new], check=True)
subprocess.run(["cc", "-O2", "-DNO_LIMITS", *inc, os.path.join(HERE, "limits.c"), os.path.join(o.old, "libfledge.a"), *libs, "-o", old], check=True)
fnew, fold = os.path.join(ROOT, "target/release/fledge"), os.path.join(o.old, "fledge")


def timed(cmd):
    t = time.perf_counter()
    subprocess.run(cmd, stdout=subprocess.DEVNULL, check=True)
    return time.perf_counter() - t


def embedded(exe, f, mode):
    r = subprocess.run([exe, f, mode, "1"], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, check=True)
    return float(r.stderr.strip().splitlines()[-1])


cols = ["run before", "run now", "embed before", "embed off", "embed on"]
print("| | " + " | ".join(cols) + " | run now/before | embed off/before | on/off |")
print("|---|" + "---:|" * (len(cols) + 3))
for b in o.only.split(",") if o.only else BENCH:
    f = os.path.join(ROOT, "bench", b, b + ".fdg")
    best = {c: 1e9 for c in cols}
    for _ in range(o.runs):
        for c, fn in [("run before", lambda: timed([fold, "run", "--interpret", f])), ("run now", lambda: timed([fnew, "run", "--interpret", f])),
                      ("embed before", lambda: embedded(old, f, "off")), ("embed off", lambda: embedded(new, f, "off")), ("embed on", lambda: embedded(new, f, "on"))]:
            best[c] = min(best[c], fn())
    pct = lambda x, y: f"{(x / y - 1) * 100:+.1f}%"
    print(f"| {b} | " + " | ".join(f"{best[c]:.3f}" for c in cols)
          + f" | {pct(best['run now'], best['run before'])} | {pct(best['embed off'], best['embed before'])} | {pct(best['embed on'], best['embed off'])} |", flush=True)
