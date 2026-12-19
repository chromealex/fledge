#!/usr/bin/env python3
"""Operators and interfaces against C++ and Rust: dispatch (1e8 dynamic calls) and fixed (1e8 fixed-point steps).
Usage: python3 bench/interfaces/run.py [runs] [--min]. Prints a markdown table of seconds (median, or best with --min)."""
import os, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
FLEDGE = os.path.join(HERE, "..", "..", "target", "release", "fledge")
ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
RUNS = int(ARGS[0]) if ARGS else 5
STAT = min if "--min" in sys.argv else statistics.median
TMP = tempfile.mkdtemp()

def build(name, kind):
    out = os.path.join(TMP, f"{name}-{kind}")
    src = os.path.join(HERE, name)
    cmd = {
        "fledge --release": [FLEDGE, "build", "--release", src + ".fdg", "-o", out],
        "fledge": [FLEDGE, "build", src + ".fdg", "-o", out],
        "c++ virtual": ["clang++", "-O3", "-std=c++20", src + ".cpp", "-o", out],
        "c++": ["clang++", "-O3", "-std=c++20", src + ".cpp", "-o", out],
        "rust dyn": ["rustc", "-C", "opt-level=3", "-C", "codegen-units=1", src + ".rs", "-o", out],
        "rust": ["rustc", "-C", "opt-level=3", "-C", "codegen-units=1", src + ".rs", "-o", out],
        "rust enum": ["rustc", "-C", "opt-level=3", "-C", "codegen-units=1", src + "_enum.rs", "-o", out],
    }[kind]
    subprocess.run(cmd, check=True, capture_output=True)
    return out

def run(exe):
    best = []
    out = None
    for _ in range(RUNS):
        t = time.perf_counter()
        r = subprocess.run([exe], capture_output=True, text=True, check=True)
        best.append(time.perf_counter() - t)
        out = r.stdout.split()
    return STAT(best), out

TABLES = {
    "dispatch": ["fledge --release", "fledge", "c++ virtual", "rust dyn", "rust enum"],
    "fixed": ["fledge --release", "fledge", "c++", "rust"],
}
for name, kinds in TABLES.items():
    res = {}
    for k in kinds:
        t, out = run(build(name, k))
        res[k] = (t, out)
    first = [float(x) for x in res[kinds[0]][1]]
    for k in kinds:
        got = [float(x) for x in res[k][1]]
        assert all(abs(a - b) <= 1e-9 * max(1, abs(a)) for a, b in zip(first, got)), (name, k, got, first)
    print(f"| {name} | " + " | ".join(f"{res[k][0]:.3f}" for k in kinds) + " |   (" + ", ".join(kinds) + ")")
