#!/usr/bin/env python3
"""Run time of the Fledge interpreter on the ten programs of bench/run.py, next to Lua and LuaJIT.

Columns: `fledge run --interpret` with the tree of closures it used before (FLEDGE_TREE=1), the same with
bytecode (now), `lua` and `luajit -joff` (its interpreter, without the JIT). Fledge times include checking.
The script stops if the outputs of the two Fledge interpreters differ.
The Lua programs are bench/NAME/NAME.lua, or NAME.lua in the folder of --lua DIR; without them, no Lua columns.

Usage: bench/interp.py [--runs 5] [--lua DIR]     prints a markdown table; bench/charts/interp.svg is drawn too.
"""
import argparse, os, platform, shutil, statistics, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import charts
from marks import mark_row, LEGEND

FLEDGE = os.path.join(HERE, "..", "target", "release", "fledge")
BENCH = ["fib", "sieve", "matmul", "nbody", "collatz", "words", "trees", "sort", "text", "pipeline"]

a = argparse.ArgumentParser()
a.add_argument("--runs", type=int, default=5)
a.add_argument("--lua", help="folder with NAME.lua for each program")
o = a.parse_args()


def lua_file(b):
    for p in [os.path.join(HERE, b, b + ".lua"), os.path.join(o.lua or "", b + ".lua")]:
        if os.path.isfile(p):
            return p
    return None


def version(cmd):
    r = subprocess.run(cmd, capture_output=True, text=True)
    return (r.stdout + r.stderr).split()[1] if r.returncode == 0 else "?"


COLS = {
    "tree (before)": lambda b, src: ([FLEDGE, "run", "--interpret", src], {"FLEDGE_TREE": "1"}),
    "bytecode": lambda b, src: ([FLEDGE, "run", "--interpret", src], {}),
}
have_lua = all(lua_file(b) for b in BENCH)
if have_lua and shutil.which("lua"):
    COLS[f"Lua {version(['lua', '-v'])}"] = lambda b, src: (["lua", lua_file(b)], {})
if have_lua and shutil.which("luajit"):
    COLS["LuaJIT -joff"] = lambda b, src: (["luajit", "-joff", lua_file(b)], {})
cols = list(COLS)

rows = []
for b in BENCH:
    src = os.path.join(HERE, b, b + ".fdg")
    t, out = {}, {}
    for _ in range(o.runs):
        for c in cols:  # interleaved, so slow moments hit everyone
            cmd, env = COLS[c](b, src)
            s = time.perf_counter()
            r = subprocess.run(cmd, capture_output=True, text=True, env={**os.environ, **env})
            t.setdefault(c, []).append(time.perf_counter() - s)
            if r.returncode:
                sys.exit(f"{c} {b}: {r.stderr}")
            out[c] = r.stdout
    if len({out[c] for c in cols[:2]}) != 1:
        sys.exit(f"{b}: outputs of Fledge differ")
    rows.append((b, {c: statistics.median(v) for c, v in t.items()}))
    print(f"{b}: " + ", ".join(f"{c} {v:.3f}" for c, v in rows[-1][1].items()), file=sys.stderr, flush=True)

cap = f"{platform.machine()} {platform.system()}, {time.strftime('%Y-%m-%d')}"
title = f"Interpreters, run time in seconds (median of {o.runs})"
os.makedirs(os.path.join(HERE, "charts"), exist_ok=True)
open(os.path.join(HERE, "charts", "interp.svg"), "w").write(charts.svg(title, rows, cols, " s", cap))
print(f"\n{LEGEND}\n")
print(f'<!-- chart: interp unit=" s" title="Interpreters" caption="{cap}" -->')
print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
for n, v in rows:
    print(f"| {n} | " + " | ".join(mark_row([f"{v[c]:.3g}" for c in cols])) + " |")
