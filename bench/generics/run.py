#!/usr/bin/env python3
"""Generics cost nothing at run time: generic.fdg (generic functions and a generic struct) against hand.fdg (the
same with one function per type), Rust generics, C++ templates and hand-written C. Also the build times.

Usage: bench/generics/run.py [runs]      prints the tables for bench/generics/README.md
Every program prints the same; the script stops if one differs.
"""
import os, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
from marks import TOL, mark_row

FLEDGE = os.path.join(HERE, "..", "..", "target", "release", "fledge")
RUNS = int(sys.argv[1]) if len(sys.argv) > 1 else 7
os.makedirs(os.path.join(HERE, "..", "..", "target"), exist_ok=True)
TMP = tempfile.mkdtemp(dir=os.path.join(HERE, "..", "..", "target"))
WORK = [("search", "binary search, `T: ord`, 2M calls on [long] and [float]"),
        ("dot", "dot product, `T: num`, 800 calls on 1M items"),
        ("stack", "`Stack[T]` with `T?`, 53M push and pop")]

def src(n):
    return os.path.join(HERE, n)

def out(n):
    return os.path.join(TMP, n)

# column: build command
BUILD = {
    "Fledge release": [FLEDGE, "build", "--release", src("generic.fdg"), "-o", out("gr")],
    "Fledge release, hand-written": [FLEDGE, "build", "--release", src("hand.fdg"), "-o", out("hr")],
    "Fledge fast": [FLEDGE, "build", src("generic.fdg"), "-o", out("gf")],
    "Fledge fast, hand-written": [FLEDGE, "build", src("hand.fdg"), "-o", out("hf")],
    "Rust": ["rustc", "-Copt-level=3", "-Ccodegen-units=1", "--edition=2021", src("generic.rs"), "-o", out("rs")],
    "C": ["clang", "-O3", src("hand.c"), "-o", out("c")],
    "C++": ["clang++", "-std=c++17", "-O3", src("generic.cpp"), "-o", out("cpp")],
}
EXE = dict(zip(BUILD, ["gr", "hr", "gf", "hf", "rs", "c", "cpp"]))

def sh(c):
    t = time.perf_counter()
    r = subprocess.run(c, capture_output=True, text=True, env={**os.environ, "FLEDGE_CACHE": "off"})
    if r.returncode:
        sys.exit(f"{' '.join(c)}\n{r.stdout}{r.stderr}")
    return time.perf_counter() - t, r.stdout

def table(title, chart, unit, rows, cols, spread):
    print(f'\n<!-- chart: {chart} unit="{unit}" title="{title}" caption="M3 Ultra, macOS 15.6, {time.strftime("%B %Y")}" -->')
    print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for name, vals in rows:
        tol = max([TOL] + list(spread.get(name, {}).values()))
        print(f"| {name} | " + " | ".join(mark_row([f"{vals[c]:.3g}" if c in vals else "–" for c in cols], tol=tol)) + " |")

def noise(xs):
    q = statistics.quantiles(xs, n=4)
    return (q[2] - q[0]) / statistics.median(xs)

for c in BUILD.values():
    sh(c)
times, spread = {}, {}
for w, _ in WORK:
    want = None
    for _ in range(RUNS):  # interleaved, so slow moments hit everyone
        for col, x in EXE.items():
            t, o = sh([out(x), w])
            if want is None:
                want = o
            elif o != want:
                sys.exit(f"{col} {w}: output differs:\n{o}\nwanted:\n{want}")
            times.setdefault(w, {}).setdefault(col, []).append(t)
rows = [(name, {c: statistics.median(v) for c, v in times[w].items()}) for w, name in WORK]
table("Run time of generic code, seconds", "generics-run-time", " s", rows, list(BUILD), {name: {c: noise(v) for c, v in times[w].items()} for w, name in WORK})

# build time: check only, fast build, optimised build
CHECK = {
    "Fledge": [FLEDGE, "check", src("generic.fdg")],
    "Fledge, hand-written": [FLEDGE, "check", src("hand.fdg")],
    "Rust": ["rustc", "--edition=2021", "--emit=metadata", "-o", out("rs.meta"), src("generic.rs")],
    "C": ["clang", "-fsyntax-only", src("hand.c")],
    "C++": ["clang++", "-std=c++17", "-fsyntax-only", src("generic.cpp")],
}
FAST = {
    "Fledge": [FLEDGE, "build", src("generic.fdg"), "-o", out("bf1")],
    "Fledge, hand-written": [FLEDGE, "build", src("hand.fdg"), "-o", out("bf2")],
    "Rust": ["rustc", "--edition=2021", src("generic.rs"), "-o", out("bf3")],
    "C": ["clang", "-O0", src("hand.c"), "-o", out("bf4")],
    "C++": ["clang++", "-std=c++17", "-O0", src("generic.cpp"), "-o", out("bf5")],
}
OPT = {k: v for k, v in zip(CHECK, [BUILD["Fledge release"], BUILD["Fledge release, hand-written"], BUILD["Rust"], BUILD["C"], BUILD["C++"]])}
bt, bs = {}, {}
for name, cmds in [("check only", CHECK), ("fast build", FAST), ("optimised build", OPT)]:
    for _ in range(RUNS):
        for col, c in cmds.items():
            bt.setdefault(name, {}).setdefault(col, []).append(sh(c)[0] * 1000)
rows = [(n, {c: statistics.median(v) for c, v in cols.items()}) for n, cols in bt.items()]
table("Build time of the benchmark, milliseconds", "generics-build-time", " ms", rows, list(CHECK), {n: {c: noise(v) for c, v in cols.items()} for n, cols in bt.items()})
