"""Benchmark of points as columns: a million points with x, y, z and mass in four arrays of f64, moved 50 times.

Each step moves every point, sums them weighted for the center of mass, then counts the points near the center.
Compiled: Fledge (vectors of four lanes, spec/simd.md), C, C++, Rust (plain loops over the arrays, which their
compilers vectorize as they can). Interpreters (bench/modules/interpreters.py) on 1/10 of the points and 1/5 of
the steps.
Usage: python3 bench/points/bench.py [runs] [--min]
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "modules"))
from common import FLEDGE, RUNS, STAT_NAME, sh, measure, table, lines, tokens, machine
from interpreters import interpreter_tables

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
N, K = 1_000_000, 50

exe = {}
for col, args in [("fledge --release", ["--release"]), ("fledge", [])]:
    exe[col] = os.path.join(TMP, col.replace(" ", "").replace("-", ""))
    sh([FLEDGE, "build", *args, os.path.join(HERE, "points.fdg"), "-o", exe[col]])
exe["c"] = os.path.join(TMP, "c")
sh(["clang", "-O3", os.path.join(HERE, "points.c"), "-o", exe["c"], "-lm"])
exe["c++"] = os.path.join(TMP, "cpp")
sh(["clang++", "-std=c++17", "-O3", os.path.join(HERE, "points.cpp"), "-o", exe["c++"]])
exe["rust"] = os.path.join(TMP, "rust")
sh(["rustc", "-Copt-level=3", "-Ccodegen-units=1", "--edition=2021", os.path.join(HERE, "points.rs"), "-o", exe["rust"]])

cols = list(exe)
t, mb = measure({v: [x, str(N), str(K)] for v, x in exe.items()})
print(f"\n## points\n\n{machine()}; {STAT_NAME} of {RUNS} runs.")
table("points: run time, seconds", [(f"{N // 1000}k points x {K}", t)], cols, chart="points-run-time", unit=" s")
table("points: peak memory, MB", [("points", mb)], cols, "{:.1f}", chart="points-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("points: size of the program, KB", [("points", size)], cols, "{:.0f}", chart="points-size", unit=" KB")
src = {"fledge --release": "points.fdg", "c": "points.c", "c++": "points.cpp", "rust": "points.rs"}
table("points: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                     ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="points-source")
interpreter_tables("points", HERE, "points", [(f"{N // 10000}k points x {K // 5}", [str(N // 10), str(K // 5)])])
shutil.rmtree(TMP, ignore_errors=True)
