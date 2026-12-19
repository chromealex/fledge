#!/usr/bin/env python3
"""kostya/benchmarks (https://github.com/kostya/benchmarks): brainfuck (bench.b, mandel.b) and primes. Fledge ports
in fdg/, the suite's programs in programs/ (unchanged, with the suite's notify library).

Usage: bench.py verify [--small] | measure [RUNS] [TASK...] | tables
"""
import os, shutil, socket, sys, threading

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import common  # noqa: E402
from common import Column, BREW  # noqa: E402

NAME = "kostya"
OUT = os.path.join(common.ROOT, "target", "public-kostya")
P = os.path.join(HERE, "programs")
BF = os.path.join(P, "brainfuck")
PR = os.path.join(P, "primes")
NOTIFY = os.path.join(P, "common", "libnotify")
# brainfuck runs a Brainfuck program given as a file; primes takes nothing. Everything at the suite's sizes.
TASKS = {
    "bf-bench": {"full": [os.path.join(BF, "bench.b")], "small": [os.path.join(BF, "bench.b")], "interp": [os.path.join(BF, "bench.b")]},
    "bf-mandel": {"full": [os.path.join(BF, "mandel.b")], "small": [os.path.join(BF, "mandel.b")], "interp": [os.path.join(BF, "mandel.b")]},
    "primes": {"full": [], "small": [], "interp": []},
}
# 31 minutes for one run: measured only when it has no number yet; README.md says which one the table has
KEEP = {("bf-mandel", "Python")}
LABEL_FULL = LABEL_INTERP = lambda t: {"bf-bench": "brainfuck bench.b", "bf-mandel": "brainfuck mandel.b", "primes": "primes 5M, prefix 32338"}[t]
REFERENCE = ["C", "C++"]
FDG = {"bf-bench": "bf", "bf-mandel": "bf", "primes": "primes"}


def normalize(t, out):
    """Go prints the primes as [a b c], the others as [a, b, c]"""
    return out.replace(b",", b"").strip() if t == "primes" else out


def prog(t):
    return "bf" if t.startswith("bf") else "primes"


def exe(lang, t):
    return os.path.join(OUT, f"{prog(t)}.{lang}")


def notify_o():
    os.makedirs(OUT, exist_ok=True)
    return ["clang", "-O3", "-c", os.path.join(NOTIFY, "libnotify.c"), "-o", os.path.join(OUT, "libnotify.o")]


# compiler flags of the suite's common/commands.mk (-march=native -> -mcpu=native; the x86 branch-alignment flag dropped)
FLAGS = ["-O3", "-mcpu=native", "-flto"]


def c_build(t):
    return [notify_o(), ["clang", *FLAGS, "-std=c2x", f"-I{NOTIFY}", os.path.join(BF, "bf.c"), os.path.join(OUT, "libnotify.o"), "-o", exe("c", t)]]


def cpp_build(t):
    src = os.path.join(BF, "bf.cpp") if prog(t) == "bf" else os.path.join(PR, "primes.cpp")
    return [notify_o(), ["clang++", *FLAGS, "-std=c++23", "-stdlib=libc++", f"-I{NOTIFY}", src, os.path.join(OUT, "libnotify.o"), "-o", exe("cpp", t)]]


def rust_build(t):
    d = os.path.join(BF, "bf.rs") if prog(t) == "bf" else os.path.join(PR, "primes.rs")
    tgt = os.path.join(OUT, "cargo")
    return [["sh", "-c", f"cd {d} && RUSTFLAGS='-C target-cpu=native' CARGO_TARGET_DIR={tgt} cargo build -q --release && cp {tgt}/release/{prog(t)} {exe('rust', t)}"]]


def go_build(t):
    d = os.path.join(BF if prog(t) == "bf" else PR, "go")
    return [["sh", "-c", f"cd {d} && go build -buildvcs=false -o {exe('gobin', t)} ./{prog(t)}"]]


def java_build(t):
    src = os.path.join(BF, "bf.java") if prog(t) == "bf" else os.path.join(PR, "Primes.java")
    return [[f"{BREW}/openjdk/bin/javac", "-d", exe("java", t) + ".classes", src]]


def cs_build(t):
    d = exe("cs", t) + ".proj"
    os.makedirs(d, exist_ok=True)
    shutil.copy(os.path.join(BF, "bf.cs"), d)
    # the suite's .csproj asks for .NET 11; .NET 10 here
    open(os.path.join(d, "brainfuck.csproj"), "w").write(open(os.path.join(BF, "brainfuck.csproj")).read().replace("net11.0", "net10.0"))
    return [["dotnet", "build", d, "-c", "Release", "-o", os.path.join(d, "bin"), "--nologo", "-v", "q"]]


def swift_build(t):
    return [notify_o(), ["swiftc", "-parse-as-library", "-O", os.path.join(OUT, "libnotify.o"), "-import-objc-header",
                         os.path.join(NOTIFY, "libnotify.h"), "-o", exe("swift", t), os.path.join(BF, "bf.swift")]]


def script(t, bf, pr):
    return os.path.join(BF, bf) if prog(t) == "bf" else os.path.join(PR, pr)


bf_only = lambda t: prog(t) == "bf"
fl = common.fledge_columns(os.path.join(HERE, "fdg"), OUT)
for c in fl.values():  # both brainfuck tasks use fdg/bf.fdg
    cmd, build = c.cmd, c._build
    c.cmd = (lambda cmd: lambda t: cmd(FDG[t]))(cmd)
    c._build = (lambda build: (lambda t: build(FDG[t])) if build else None)(build)
    c._has = lambda t: True

COLUMNS = {
    "Fledge release": fl["Fledge release"],
    "Fledge fast": fl["Fledge fast"],
    "C": Column(lambda t: [exe("c", t)], c_build, bf_only),
    "C++": Column(lambda t: [exe("cpp", t)], cpp_build),
    "Rust": Column(lambda t: [exe("rust", t)], rust_build),
    "Go": Column(lambda t: [exe("gobin", t)], go_build),
    "Java": Column(lambda t: [f"{BREW}/openjdk/bin/java", "-cp", exe("java", t) + ".classes", "bf" if prog(t) == "bf" else "Primes"], java_build),
    "C#": Column(lambda t: [os.path.join(exe("cs", t) + ".proj", "bin", "brainfuck")], cs_build, bf_only),
    "Swift": Column(lambda t: [exe("swift", t)], swift_build, bf_only),
    "Fledge interp": fl["Fledge interp"],
    "Fledge run": fl["Fledge run"],
    "Node.js": Column(lambda t: ["node", script(t, "bf.js", "primes.js")], None, None, "interp"),
    "Bun": Column(lambda t: ["bun", script(t, "bf.js", "primes.js")], None, lambda t: shutil.which("bun") is not None, "interp"),
    "Python": Column(lambda t: ["python3", script(t, "bf3.py", "primes.py")], None, None, "interp"),
    "PyPy": Column(lambda t: ["pypy3", script(t, "bf3.py", "primes.py")], None, lambda t: shutil.which("pypy3") is not None, "interp"),
    "PHP": Column(lambda t: ["php", "-n", "-ddisplay_errors=stderr", "-dmemory_limit=-1", "-dopcache.enable_cli=1", "-dopcache.jit=tracing", "-dopcache.jit_buffer_size=64M", script(t, "bf.php", "")], None, bf_only, "interp"),
    "Ruby": Column(lambda t: ["ruby", "--yjit", script(t, "bf.rb", "primes.rb")], None, None, "interp"),
}


def listen():
    """the suite's programs report their start and stop to its harness (xtime.rb) on port 9001, and bf.php ends
    without running when nobody listens: accept and read the messages, as xtime.rb does"""
    srv = socket.create_server(("127.0.0.1", 9001), backlog=64)

    def serve():
        while True:
            c, _ = srv.accept()
            with c:
                while c.recv(4096):
                    pass
    threading.Thread(target=serve, daemon=True).start()


if __name__ == "__main__":
    if set(sys.argv[1:2]) & {"verify", "measure"}:
        listen()
    common.main(sys.modules[__name__], "kostya/benchmarks")
