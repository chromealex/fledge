#!/usr/bin/env python3
"""Run time of `fledge run` (Cranelift JIT) and `fledge run --interpret` on the ten programs of bench/run.py.

Both include checking and, for the JIT, making machine code. The script stops if the outputs differ.
Usage: bench/interp.py [runs]      prints a markdown table; bench/charts/interp.svg is drawn too.
"""
import os, platform, statistics, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import charts
from marks import mark_row, LEGEND

FLEDGE = os.path.join(HERE, "..", "target", "release", "fledge")
RUNS = int(sys.argv[1]) if len(sys.argv) > 1 else 5
BENCH = ["fib", "sieve", "matmul", "nbody", "collatz", "words", "trees", "sort", "text", "pipeline"]
COLS = ["fledge run", "fledge run --interpret"]

rows = []
for b in BENCH:
    src = os.path.join(HERE, b, b + ".fdg")
    t, out = {}, {}
    for _ in range(RUNS):
        for c in COLS:
            s = time.perf_counter()
            r = subprocess.run([FLEDGE, *c.split()[1:], src], capture_output=True, text=True)
            t.setdefault(c, []).append(time.perf_counter() - s)
            if r.returncode:
                sys.exit(f"{c} {b}: {r.stderr}")
            out[c] = r.stdout
    if len(set(out.values())) != 1:
        sys.exit(f"{b}: outputs differ")
    rows.append((b, {c: statistics.median(v) for c, v in t.items()}))
    print(f"{b}: {rows[-1][1]}", file=sys.stderr, flush=True)

cap = f"{platform.machine()} {platform.system()}, {time.strftime('%Y-%m-%d')}"
title = f"JIT and interpreter, run time in seconds (median of {RUNS})"
os.makedirs(os.path.join(HERE, "charts"), exist_ok=True)
open(os.path.join(HERE, "charts", "interp.svg"), "w").write(charts.svg(title, rows, COLS, " s", cap))
print(f"\n{LEGEND}\n")
print(f'<!-- chart: interp unit=" s" title="JIT and interpreter" caption="{cap}" -->')
print("| | " + " | ".join(COLS) + " | interpreter / JIT |\n|---|---:|---:|---:|")
for n, v in rows:
    print(f"| {n} | " + " | ".join(mark_row([f"{v[c]:.3g}" for c in COLS])) + f" | {v[COLS[1]] / v[COLS[0]]:.1f}x |")
