#!/usr/bin/env python3
"""Are We Fast Yet (https://github.com/smarr/are-we-fast-yet): the 14 benchmarks. Fledge ports in fdg/, the suite's
implementations in programs/<language>/ (unchanged). Each program checks its own result; a run counts when it
ends with status 0 and reports success, so outputs are compared as "ok".

Usage: bench.py verify [--small] | measure [RUNS] [TASK...] | tables
"""
import os, re, shlex, shutil, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import common  # noqa: E402
from common import Column, BREW  # noqa: E402

NAME = "awfy"
OUT = os.path.join(common.ROOT, "target", "public-awfy")
P = os.path.join(HERE, "programs")
# inner iterations of the suite's rebench.conf; full: 10 outer iterations (the suite's count for slower VMs),
# interp: 1 outer iteration; small: a size every implementation verifies
INNER = {"DeltaBlue": 12000, "Richards": 100, "Json": 100, "CD": 250, "Havlak": 1500, "Bounce": 1500, "List": 1500,
         "Mandelbrot": 500, "NBody": 250000, "Permute": 1000, "Queens": 1000, "Sieve": 3000, "Storage": 1000,
         "Towers": 600}
SMALL = {"DeltaBlue": 100, "Richards": 2, "Json": 1, "CD": 10, "Havlak": 1, "Bounce": 5, "List": 5, "Mandelbrot": 30,
         "NBody": 1000, "Permute": 3, "Queens": 3, "Sieve": 3, "Storage": 3, "Towers": 3}
TASKS = {t: {"full": [t, 10, n], "interp": [t, 1, n], "small": [t, 1, SMALL[t]]} for t, n in INNER.items()}
LABEL_FULL = lambda t: f"{t} 10 x {INNER[t]}"
LABEL_INTERP = lambda t: f"{t} 1 x {INNER[t]}"
REFERENCE = ["Fledge release"]


def normalize(t, out):
    # Fledge ports print "Name: ok"; the suite's harnesses print per-iteration times and "Total Runtime"
    text = out.decode(errors="replace")
    if text.strip() == f"{t}: ok" or re.search(r"Total Runtime: \d+us", text):
        return b"ok"
    return out


def fledge():
    """the suite's harness takes the benchmark's name first; a Fledge port is one program per benchmark"""
    cols = common.fledge_columns(os.path.join(HERE, "fdg"), OUT)
    for c in cols.values():
        cmd, build = c.cmd, c._build
        # the name argument is dropped: `sh -c 'shift; exec CMD "$@"' sh NAME ITERATIONS INNER`
        c.cmd = (lambda cmd: lambda t: ["sh", "-c", "shift; exec " + shlex.join(cmd(t.lower())) + ' "$@"', "sh"])(cmd)
        c._build = (lambda build: (lambda t: build(t.lower())) if build else None)(build)
    return cols


def in_dir(d, *cmd):
    """runs cmd in directory d (the harnesses load the benchmarks from the current directory)"""
    return ["sh", "-c", f'cd "{d}" && exec "$@"', "sh", *cmd]


CPP = os.path.join(P, "C++", "src")
CS = os.path.join(OUT, "csharp")


def ruby_cmd(t):
    # Only Havlak instantiates SOM's Set. Keep the upstream files unchanged.
    setup = ["-r", os.path.join(HERE, "som_set.rb")] if t == "Havlak" else []
    return in_dir(os.path.join(P, "Ruby"), "ruby", "--yjit", *setup, "harness.rb")


def cpp_build(t):
    # benchmarks/C++/build.sh: clang++ -O3 -flto -march=native -ffp-contract=off -std=c++17 (-mcpu on arm64)
    srcs = [os.path.join(CPP, f) for f in ("harness.cpp", "deltablue.cpp", "memory/object_tracker.cpp", "richards.cpp")]
    e = os.path.join(OUT, "harness-cpp")
    return [] if os.path.exists(e) else [["clang++", "-O3", "-flto", "-mcpu=native", "-ffp-contract=off", "-std=c++17", *srcs, "-o", e]]


def java_build(t):
    d = os.path.join(OUT, "java-classes")
    if os.path.exists(d):
        return []
    srcs = []
    for root, _, files in os.walk(os.path.join(P, "Java", "src")):
        srcs += [os.path.join(root, f) for f in files if f.endswith(".java")]
    return [[f"{BREW}/openjdk/bin/javac", "-d", d, *srcs]]


def cs_build(t):
    if os.path.exists(os.path.join(CS, "bin", "Benchmarks")):
        return []
    os.makedirs(CS, exist_ok=True)
    for f in os.listdir(os.path.join(P, "CSharp")):
        if f.endswith(".cs"):
            shutil.copy(os.path.join(P, "CSharp", f), CS)
    # the suite targets .NET 11; .NET 10 here
    open(os.path.join(CS, "Benchmarks.csproj"), "w").write(
        open(os.path.join(P, "CSharp", "Benchmarks.csproj")).read().replace("net11.0", "net10.0"))
    return [["dotnet", "build", CS, "-c", "Release", "-o", os.path.join(CS, "bin"), "--nologo", "-v", "q"]]


has = lambda tool: (lambda t: shutil.which(tool) is not None)
fl = fledge()
COLUMNS = {
    "Fledge release": fl["Fledge release"],
    "Fledge fast": fl["Fledge fast"],
    "C++": Column(lambda t: [os.path.join(OUT, "harness-cpp")], cpp_build),
    "Java": Column(lambda t: [f"{BREW}/openjdk/bin/java", "-cp", os.path.join(OUT, "java-classes"), "Harness"], java_build),
    "C#": Column(lambda t: [os.path.join(CS, "bin", "Benchmarks")], cs_build),
    "Fledge interp": fl["Fledge interp"],
    "Fledge run": fl["Fledge run"],
    "Node.js": Column(lambda t: in_dir(os.path.join(P, "JavaScript"), "node", "harness.js"), None, None, "interp"),
    "Bun": Column(lambda t: in_dir(os.path.join(P, "JavaScript"), "bun", "harness.js"), None, has("bun"), "interp"),
    "Python": Column(lambda t: in_dir(os.path.join(P, "Python"), "python3", "harness.py"), None, None, "interp"),
    "PyPy": Column(lambda t: in_dir(os.path.join(P, "Python"), "pypy3", "harness.py"), None, has("pypy3"), "interp"),
    "Ruby": Column(ruby_cmd, None, None, "interp"),
    "Lua": Column(lambda t: in_dir(os.path.join(P, "Lua"), "lua", "harness.lua"), None, has("lua"), "interp"),
    "LuaJIT": Column(lambda t: in_dir(os.path.join(P, "Lua"), "luajit", "harness.lua"), None, has("luajit"), "interp"),
}

if __name__ == "__main__":
    common.main(sys.modules[__name__], "Are We Fast Yet")
