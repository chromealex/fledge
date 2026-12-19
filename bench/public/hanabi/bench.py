#!/usr/bin/env python3
"""hanabi1224/Programming-Language-Benchmarks: nsieve, merkletrees, lru, coro-prime-sieve. Fledge ports in fdg/,
the suite's programs in programs/ (unchanged but for LF line ends). Every program the suite lists for a language
(bench/bench_<lang>.yaml) is a column "Lang #file"; the tables keep the fastest of each language.

Usage: bench.py verify [--small] | measure [RUNS] [TASK...] | tables
"""
import os, shutil, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import common  # noqa: E402
from common import Column, BREW  # noqa: E402

NAME = "hanabi"
OUT = os.path.join(common.ROOT, "target", "public-hanabi")
P = os.path.join(HERE, "programs")
# full: the larger test size of the suite (bench.yaml); coro-prime-sieve uses the smaller one, 1000, because Fledge
# tasks are threads and 4000 of them take minutes; interp: the smaller test size; small: the suite's unit tests
TASKS = {
    "nsieve": {"full": [12], "interp": [10], "small": [4]},
    "merkletrees": {"full": [17], "interp": [15], "small": [9]},
    "lru": {"full": [1000, 3000000], "interp": [100, 500000], "small": [10, 1000]},
    "coro-prime-sieve": {"full": [1000], "interp": [1000], "small": [100]},
}
LABEL_FULL = lambda t: f"{t} {' '.join(map(str, TASKS[t]['full']))}"
LABEL_INTERP = lambda t: f"{t} {' '.join(map(str, TASKS[t]['interp']))}"
REFERENCE = ["Fledge release"]  # checked against the suite's expected outputs below, at the small size
COLLAPSE = True

# the programs of bench/bench_<lang>.yaml
LIST = {
    "C": {"nsieve": ["1.c"]},
    "C++": {"nsieve": ["1.cpp"]},
    "Rust": {"nsieve": ["1.rs", "2.rs"], "merkletrees": ["1.rs"], "lru": ["0-unsafe.rs", "1.rs"],
             "coro-prime-sieve": ["1.rs", "3.rs", "3-m.rs", "4.rs", "5.rs"]},
    "Go": {"nsieve": ["1.go", "2.go"], "merkletrees": ["1.go", "2.go"], "lru": ["3.go"], "coro-prime-sieve": ["1.go"]},
    "Java": {"nsieve": ["1.java", "2.java"], "merkletrees": ["1.java"], "coro-prime-sieve": ["1.java"]},
    "C#": {"nsieve": ["1.cs", "2.cs"], "merkletrees": ["1.cs", "2.cs"], "lru": ["1.cs", "2.cs"], "coro-prime-sieve": ["1.cs"]},
    # Zig: the suite's programs are written for an older Zig and do not build with Zig 0.17 (std.io, hash_map)
    "Node.js": {"merkletrees": ["1.js"], "lru": ["1.js", "2.js"], "coro-prime-sieve": ["1.js"]},
    "Bun": {"merkletrees": ["1.js"], "lru": ["1.js", "2.js"], "coro-prime-sieve": ["1.js"]},
    "Python": {"nsieve": ["1.py", "2.py"], "merkletrees": ["1.py"], "lru": ["1.py", "2.py"], "coro-prime-sieve": ["1.py"]},
    "PyPy": {"nsieve": ["1.py", "2.py"], "merkletrees": ["1.py"], "lru": ["1.py", "2.py"]},
    "Ruby": {"nsieve": ["1.rb"], "merkletrees": ["1.rb"], "lru": ["1.rb"], "coro-prime-sieve": ["1.rb"]},
    "Lua": {"merkletrees": ["1.lua"]},
    "PHP": {"merkletrees": ["1.php"]},
}
INTERP = {"Node.js", "Bun", "Python", "PyPy", "Ruby", "Lua", "PHP"}


def normalize(t, out):
    return out


def src(t, f):
    return os.path.join(P, t, f)


def exe(lang, t, f):
    return os.path.join(OUT, f"{t}.{lang.replace('#', 'cs').replace('+', 'p')}.{f.replace('.', '_')}")


RUST = os.path.join(HERE, "rust")


def build(lang, t, f):
    e = exe(lang, t, f)
    if lang == "C":
        # include/c/app.rsp: -O3 -fomit-frame-pointer -march=broadwell (here -mcpu=native) -fopenmp -pthread
        return [["clang", "-O3", "-fomit-frame-pointer", "-mcpu=native", "-pthread", src(t, f), "-o", e, "-lm"]]
    if lang == "C++":
        return [["clang++", "-O3", "-fomit-frame-pointer", "-mcpu=native", "-std=c++20", "-pthread", src(t, f), "-o", e]]
    if lang == "Rust":
        b = f"{t.replace('-', '_')}_{f[:-3].replace('-', '_')}"
        os.makedirs(os.path.join(RUST, "src", "bin"), exist_ok=True)
        shutil.copy(src(t, f), os.path.join(RUST, "src", "bin", b + ".rs"))
        return [["sh", "-c", f"cd {RUST} && cargo build -q --release --bin {b} && cp {OUT}/cargo/release/{b} {e}"]]
    if lang == "Go":
        d = e + ".go"
        os.makedirs(d, exist_ok=True)
        shutil.copy(src(t, f), os.path.join(d, "main.go"))
        open(os.path.join(d, "go.mod"), "w").write("module app/v2\n\ngo 1.17\n")
        return [["sh", "-c", f"cd {d} && go mod tidy >/dev/null 2>&1; go build -o {e} ."]]
    if lang == "Java":
        return [[f"{BREW}/openjdk/bin/javac", "--enable-preview", "--release", "27", "--add-modules", "jdk.incubator.vector",
                 "-d", e + ".classes", src(t, f)]]
    if lang == "C#":
        d = e + ".proj"
        os.makedirs(d, exist_ok=True)
        shutil.copy(src(t, f), os.path.join(d, "app.cs"))
        shutil.copy(os.path.join(HERE, "csharp", "app.csproj"), d)
        return [["dotnet", "build", d, "-c", "Release", "-o", os.path.join(d, "bin"), "--nologo", "-v", "q"]]
    if lang == "Zig":
        return [["zig", "build-exe", "-OReleaseFast", f"-femit-bin={e}", src(t, f)]]
    return []


def cmd(lang, t, f):
    e = exe(lang, t, f)
    return {
        "Java": lambda: [f"{BREW}/openjdk/bin/java", "--enable-preview", "--add-modules", "jdk.incubator.vector", "-cp", e + ".classes", "app"],
        "C#": lambda: [os.path.join(e + ".proj", "bin", "app")],
        "Node.js": lambda: ["node", "--stack-size=10000", src(t, f)],
        "Bun": lambda: ["bun", src(t, f)],
        "Python": lambda: ["python3", "-OO", src(t, f)],
        "PyPy": lambda: ["pypy3", src(t, f)],
        "Ruby": lambda: ["ruby", "--yjit", "-W0", src(t, f)],
        "Lua": lambda: ["lua", src(t, f)],
        "PHP": lambda: ["php", "-n", "-dopcache.enable_cli=1", "-dopcache.jit=tracing", "-dopcache.jit_buffer_size=128M", src(t, f)],
    }.get(lang, lambda: [e])()


def installed(lang):
    tool = {"Zig": "zig", "Bun": "bun", "PyPy": "pypy3", "Lua": "lua", "PHP": "php"}.get(lang)
    return tool is None or shutil.which(tool) is not None


fl = common.fledge_columns(os.path.join(HERE, "fdg"), OUT)
COLUMNS = {"Fledge release": fl["Fledge release"], "Fledge fast": fl["Fledge fast"]}
for kind in ("compiled", "interp"):
    if kind == "interp":
        COLUMNS["Fledge interp"] = fl["Fledge interp"]
        COLUMNS["Fledge run"] = fl["Fledge run"]
    for lang, tasks in LIST.items():
        if (lang in INTERP) != (kind == "interp") or not installed(lang):
            continue
        files = sorted({f for fs in tasks.values() for f in fs})
        for f in files:
            COLUMNS[f"{lang} #{f.rsplit('.', 1)[0]}"] = Column(
                (lambda lang, f: lambda t: cmd(lang, t, f))(lang, f),
                (lambda lang, f: lambda t: build(lang, t, f))(lang, f),
                (lambda tasks, f: lambda t: f in tasks.get(t, []))(tasks, f), kind)

if __name__ == "__main__":
    common.main(sys.modules[__name__], "hanabi1224 Programming-Language-Benchmarks")
