#!/usr/bin/env python3
"""plb2 (https://github.com/attractivechaos/plb2): nqueen, matmul, sudoku, bedcov. Fledge ports in fdg/, the
suite's own programs in programs/ (unchanged).

Usage: bench.py verify [--small] | measure [RUNS] [--compiled-only] [TASK...] | tables
"""
import os, re, shutil, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import common  # noqa: E402
from common import Column, BREW  # noqa: E402

NAME = "plb2"
OUT = os.path.join(common.ROOT, "target", "public-plb2")
P = os.path.join(HERE, "programs")
# Every program runs with no arguments, at the suite's sizes (not all programs read a size from the command line):
# nqueen 15, matmul 1500, sudoku 4000 puzzles, bedcov 1,000,000 intervals. The tests run the Fledge ports smaller.
SIZE = {"nqueen": "15", "matmul": "1500", "sudoku": "200 x 20", "bedcov": "1,000,000"}
TASKS = {t: {"full": [], "small": [], "interp": []} for t in SIZE}
LABEL_FULL = LABEL_INTERP = lambda t: f"{t} {SIZE[t]}"


def normalize(t, out):
    """the programs print the matmul result with different digits (printf %f, repr...): compare 6 decimals"""
    if t == "matmul":
        return b"%.6f" % float(out.split()[0])
    return out.replace(b"\r\n", b"\n").rstrip()
REFERENCE = ["C"]


def src(lang, t, ext):
    return os.path.join(P, lang, f"{t}.{ext}")


def exe(lang, t):
    return os.path.join(OUT, f"{t}.{lang}")


def has(lang, ext):
    return lambda t: os.path.exists(src(lang, t, ext))


def csharp(t):
    d = exe("csharp", t) + ".proj"
    os.makedirs(d, exist_ok=True)
    shutil.copy(src("csharp", t, "cs"), d)
    # the suite's .csproj asks for net8.0 and native AOT; here .NET 10 with the JIT (no AOT toolchain download)
    proj = open(src("csharp", t, "csproj"), encoding="utf-8-sig").read()
    proj = proj.replace("net8.0", "net10.0").replace("<PublishAot>true</PublishAot>", "")
    open(os.path.join(d, f"{t}.csproj"), "w").write(proj)
    return [["dotnet", "build", d, "-c", "Release", "-o", os.path.join(d, "bin"), "--nologo", "-v", "q"]]


def java(t):
    d = exe("java", t) + ".classes"
    os.makedirs(d, exist_ok=True)
    return [[f"{BREW}/openjdk/bin/javac", "-d", d, src("java", t, "java")]]


COLUMNS = {
    **{k: v for k, v in common.fledge_columns(os.path.join(HERE, "fdg"), OUT).items() if k in ("Fledge release", "Fledge fast")},
    # the suite's Makefiles: clang -O3 -fwrapv -flto, rustc -C opt-level=3, go build, javac, swiftc -Ounchecked
    "C": Column(lambda t: [exe("c", t)], lambda t: [["clang", "-O3", "-fwrapv", "-flto", src("c", t, "c"), "-o", exe("c", t)]]),
    # the suite's Rust bedcov prints 8195479573 where all others print 8195494005: left out
    "Rust": Column(lambda t: [exe("rust", t)], lambda t: [["rustc", "-C", "debuginfo=0", "-C", "opt-level=3", src("rust", t, "rs"), "-o", exe("rust", t)]], lambda t: t != "bedcov"),
    "Go": Column(lambda t: [exe("go", t)], lambda t: [["go", "build", "-o", exe("go", t), src("go", t, "go")]], has("go", "go")),
    "Java": Column(lambda t: [f"{BREW}/openjdk/bin/java", "-cp", exe("java", t) + ".classes", t], java, has("java", "java")),
    "C#": Column(lambda t: [os.path.join(exe("csharp", t) + ".proj", "bin", t)], csharp, has("csharp", "cs")),
    "Swift": Column(lambda t: [exe("swift", t)], lambda t: [["swiftc", "-Ounchecked", src("swift", t, "swift"), "-o", exe("swift", t)]], has("swift", "swift")),
    "Zig": Column(lambda t: [exe("zig", t)], lambda t: [["zig", "build-exe", "-OReleaseFast", f"-femit-bin={exe('zig', t)}", src("zig", t, "zig")]],
                  lambda t: shutil.which("zig") is not None and os.path.exists(src("zig", t, "zig"))),
    **{k: v for k, v in common.fledge_columns(os.path.join(HERE, "fdg"), OUT).items() if k in ("Fledge interp", "Fledge run")},
    "Node.js": Column(lambda t: ["node", src("javascript", t, "js")], None, has("javascript", "js"), "interp"),
    "Bun": Column(lambda t: ["bun", src("javascript", t, "js")], None, lambda t: shutil.which("bun") and os.path.exists(src("javascript", t, "js")), "interp"),
    "Python": Column(lambda t: ["python3", src("python", t, "py")], None, has("python", "py"), "interp"),
    "PyPy": Column(lambda t: ["pypy3", src("python", t, "py")], None, lambda t: shutil.which("pypy3") and os.path.exists(src("python", t, "py")), "interp"),
    "PHP": Column(lambda t: ["php", "-n", "-dmemory_limit=-1", "-dopcache.enable_cli=1", "-dopcache.jit=tracing", "-dopcache.jit_buffer_size=64M", src("php", t, "php")], None, has("php", "php"), "interp"),
    "Ruby": Column(lambda t: ["ruby", "--yjit", src("ruby", t, "rb")], None, has("ruby", "rb"), "interp"),
    # Lua programs that use LuaJIT's bit library run only on LuaJIT
    "Lua": Column(lambda t: ["lua", src("lua", t, "lua")], None, lambda t: os.path.exists(src("lua", t, "lua")) and 'require("bit")' not in open(src("lua", t, "lua")).read(), "interp"),
    "LuaJIT": Column(lambda t: ["luajit", src("lua", t, "lua")], None, has("lua", "lua"), "interp"),
}

if __name__ == "__main__":
    common.main(sys.modules[__name__], "plb2")
