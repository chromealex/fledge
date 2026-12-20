#!/usr/bin/env python3
"""f32 benchmarks: nbody32 and matmul32 in Fledge, Rust (f32), C (float), C++ (float), Node.js (Float32Array,
Math.fround) and Python (numpy.float32). Every program prints the same answer; the script stops if one differs.

C and C++ are built with -ffp-contract=off, as Fledge builds its C, so that all give the same bits.
Lua, PHP and Ruby have no 32-bit float, so the interpreters table has no column for them.

Usage: bench/f32/run.py [--runs 5] [--base PATH]    prints markdown tables (see bench/f32/README.md)
  --compare-index PREVIOUS [--index-only] compares the previous and current compiler on matmul32.
  --base PATH [--base-tree DIR]: also the f64 programs of bench/ with another fledge binary (and the sources of
  its tree, written before `float` became f32), to see that f64 did not get slower.
"""
import argparse, atexit, os, shutil, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
from marks import mark_row, LEGEND
from samples import paired_medians

FLEDGE = os.path.join(HERE, "..", "..", "target", "release", "fledge")
a = argparse.ArgumentParser()
a.add_argument("--runs", type=int, default=5)
a.add_argument("--compare-index", help="previous compiler for paired matmul32 checks on stderr")
a.add_argument("--index-only", action="store_true", help="stop after the paired index check")
a.add_argument("--base")
a.add_argument("--base-tree")
o = a.parse_args()
if o.index_only and not o.compare_index:
    a.error("--index-only requires --compare-index")
if o.runs < 1:
    a.error("--runs must be positive")
TMP = tempfile.mkdtemp()
atexit.register(shutil.rmtree, TMP)
# program: (argument of the compiled table, argument of the interpreters table)
PROGS = {"nbody32": ("5000000", "100000"), "matmul32": ("800", "200")}


def sh(c):
    r = subprocess.run(c, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{' '.join(c)}\n{r.stdout}{r.stderr}")
    return r.stdout.strip()


def timed(cmd):
    t = time.perf_counter()
    out = sh(cmd)
    return time.perf_counter() - t, out


def build(p):
    s, x = os.path.join(HERE, p), os.path.join(TMP, p)
    sh([FLEDGE, "build", "--release", s + ".fdg", "-o", x + "-rel"])
    sh([FLEDGE, "build", s + ".fdg", "-o", x + "-fast"])
    sh(["rustc", "-Copt-level=3", "-Ccodegen-units=1", "--edition=2021", s + ".rs", "-o", x + "-rs"])
    sh(["clang", "-O3", "-ffp-contract=off", s + ".c", "-o", x + "-c", "-lm"])
    sh(["clang++", "-std=c++17", "-O3", "-ffp-contract=off", s + ".cpp", "-o", x + "-cpp"])
    return {"Fledge release": [x + "-rel"], "Fledge fast": [x + "-fast"], "Rust": [x + "-rs"], "C": [x + "-c"], "C++": [x + "-cpp"]}


def interps(p):
    s = os.path.join(HERE, p)
    c = {"Fledge interp": [FLEDGE, "run", "--interpret", s + ".fdg"], "Fledge JIT": [FLEDGE, "run", s + ".fdg"]}
    c["Python (numpy)"] = [sys.executable, s + ".py"]
    if shutil.which("node"):
        c["Node.js"] = ["node", s + ".js"]
    if shutil.which("bun"):
        c["Bun"] = ["bun", s + ".js"]
    return c


def measure(cmds, arg):
    args = [arg] if arg else []
    return paired_medians(timed, {k: cmd + args for k, cmd in cmds.items()}, o.runs)


def index_check(previous):
    src = os.path.join(HERE, "matmul32.fdg")
    commands = {}
    for name, f in (("before", previous), ("after", FLEDGE)):
        exe = os.path.join(TMP, "matmul-" + name)
        sh([f, "build", src, "-o", exe])
        commands["build " + name] = [exe]
        commands["run " + name] = [f, "run", src]
    for n in PROGS["matmul32"]:
        print(f"matmul32({n}) median seconds, {o.runs} runs: {measure(commands, n)}", file=sys.stderr, flush=True)


def table(name, title, rows, cols):
    print(f'\n<!-- chart: {name} unit=" s" title="{title}" caption="{os.uname().machine} {os.uname().sysname}, {time.strftime("%Y-%m-%d")}" -->')
    print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for label, t in rows:
        print(f"| {label} | " + " | ".join(mark_row([f"{t[c]:.3g}" if c in t else "–" for c in cols])) + " |")


if o.compare_index:
    index_check(o.compare_index)
    if o.index_only:
        sys.exit(0)
print(LEGEND)
comp, intr = [], []
for p, (big, small) in PROGS.items():
    comp.append((f"{p}({big})", measure(build(p), big)))
    print(f"{p}: compiled done", file=sys.stderr, flush=True)
    intr.append((f"{p}({small})", measure(interps(p), small)))
    print(f"{p}: interpreters done", file=sys.stderr, flush=True)
table("f32-compiled", "f32: run time, compiled", comp, ["Fledge release", "Fledge fast", "Rust", "C", "C++"])
icols = ["Fledge interp", "Fledge JIT", "Python (numpy)", "Node.js"] + (["Bun"] if shutil.which("bun") else [])
table("f32-interp", "f32: run time, interpreters", intr, icols)

if o.base:  # f64 programs of bench/: this compiler against another one
    rows = []
    for b in ["fib", "sieve", "matmul", "nbody", "collatz", "sort"]:
        s = os.path.join(HERE, "..", b, b + ".fdg")
        cmds = {}
        old = os.path.join(o.base_tree, "bench", b, b + ".fdg") if o.base_tree else s
        for who, f, src in [("before", o.base, old), ("after", FLEDGE, s)]:
            for mode, flag in [("release", ["--release"]), ("fast", [])]:
                x = os.path.join(TMP, f"{b}-{who}-{mode}")
                sh([f, "build", *flag, src, "-o", x])
                cmds[f"{mode} {who}"] = [x]
        rows.append((b, measure(cmds, None)))
        print(f"{b}: f64 done", file=sys.stderr, flush=True)
    table("f32-f64-check", "f64 programs before and after f32", rows, ["release before", "release after", "fast before", "fast after"])
