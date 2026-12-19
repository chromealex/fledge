#!/usr/bin/env python3
"""Compare Fledge with Rust, C, C++ and hand-written assembly: run time, peak memory, binary size, build time.

Every program computes the same answer; the script stops if any output differs.
Usage: bench/run.py [runs] [--native] [--build-time] [--min]      (needs rustc, clang, clang++, gcc; nasm for the x86-64 assembly)
       bench/run.py [runs] --scripting [NAME...]   Fledge as a scripting language, against Node.js, PHP, Python, Ruby, Lua...
       bench/run.py --modules [NAME...] [runs]   benchmarks of standard modules, see bench/modules/README.md
       bench/run.py --threads [runs]             parallel, spawn and channels, see bench/threads/README.md
C is built with both clang and gcc; the tables show the faster one. With --native every compiler may use
all instructions of this machine. --build-time: only the build times of bench/big. --min: the best run
instead of the median, for a busy machine.
"""
import os, platform, shutil, statistics, subprocess, sys, tempfile, time

if "--modules" in sys.argv:  # benchmarks of standard modules: bench/run.py --modules [NAME...] [runs]
    sys.exit(subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "modules", "run.py"),
                             *[a for a in sys.argv[1:] if a != "--modules"]]).returncode)

if "--threads" in sys.argv:  # bench/run.py --threads [runs] [--rust-only]
    sys.exit(subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "threads", "bench.py"),
                             *[a for a in sys.argv[1:] if a != "--threads"]]).returncode)

HERE = os.path.dirname(os.path.abspath(__file__))
FLEDGE = os.path.join(HERE, "..", "target", "release", "fledge")
NATIVE = "--native" in sys.argv
BUILD_ONLY = "--build-time" in sys.argv
SCRIPTING = "--scripting" in sys.argv
MIN = "--min" in sys.argv
STAT, STAT_NAME = (min, "min") if MIN else (statistics.median, "median")
ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
RUNS = int(ARGS[0]) if ARGS and ARGS[0].isdigit() else 5 if SCRIPTING else 7
# assembly: <name>.asm is x86-64 for Linux (nasm); <name>.arm64.s (baseline) and <name>.arm64.opt.s (optimised)
# are AArch64 for macOS, turned into ELF syntax on Linux
ASM_X86 = platform.system() == "Linux" and platform.machine() == "x86_64" and shutil.which("nasm") is not None
ASM_ARM = platform.machine() in ("arm64", "aarch64")
ASM_SRC = {"ASM x86": ".asm", "ASM ARM": ".arm64.s", "ASM ARM opt": ".arm64.opt.s"}
# under target/, where no cleaner of the system temporary folder removes it during a long run
os.makedirs(os.path.join(HERE, "..", "target"), exist_ok=True)
TMP = tempfile.mkdtemp(dir=os.path.join(HERE, "..", "target"))
BENCH = ["fib", "sieve", "matmul", "nbody", "collatz", "words", "trees", "sort", "text", "pipeline"]
ONE = "fledge --release, 1 thread"
COLS = ["fledge --release", ONE, "fledge", "rust", "c", "c++", "ASM x86", "ASM ARM", "ASM ARM opt"]

def arm_asm(src, out):
    """path of the AArch64 assembly to build: the Apple file itself, or an ELF copy of it on Linux"""
    if platform.system() == "Darwin" or not os.path.exists(src):
        return src
    import re
    t = open(src).read()
    t = re.sub(r"\b_(main|printf|malloc|calloc)\b", r"\1", t)
    t = re.sub(r"(\w+)@PAGEOFF", r":lo12:\1", t).replace("@PAGE", "")
    t = re.sub(r"\.section __TEXT,__(cstring|literal8).*", ".section .rodata", t).replace(".section __DATA,__data", ".data")
    dst = out + "." + os.path.basename(src)
    open(dst, "w").write(t)
    return dst

def cmds(src, out):
    """language -> list of commands that build src.<ext> into out"""
    m = ["-march=native"] if NATIVE else []
    return {
        "ASM x86": [["nasm", "-f", "elf64", src + ".asm", "-o", out + ".o"], ["cc", out + ".o", "-o", out]],
        "ASM ARM": [["clang", arm_asm(src + ".arm64.s", out), "-o", out]] if ASM_ARM else [],
        "ASM ARM opt": [["clang", arm_asm(src + ".arm64.opt.s", out), "-o", out]] if ASM_ARM else [],
        "c clang": [["clang", "-O3", *m, src + ".c", "-o", out, "-lm"]],
        "c gcc": [["gcc", "-O3", *m, src + ".c", "-o", out, "-lm"]],
        "c++": [["clang++", "-std=c++17", "-O3", *m, src + ".cpp", "-o", out]],
        "rust": [["rustc", "-Copt-level=3", "-Ccodegen-units=1", "--edition=2021", *(["-Ctarget-cpu=native"] if NATIVE else []), src + ".rs", "-o", out]],
        "fledge --release": [[FLEDGE, "build", "--release", *(["--native"] if NATIVE else []), src + ".fdg", "-o", out]],
        "fledge": [[FLEDGE, "build", src + ".fdg", "-o", out]],
    }

def sh(c):
    t = time.perf_counter()
    r = subprocess.run(c, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{' '.join(c)}\n{r.stdout}{r.stderr}")
    return time.perf_counter() - t, r.stdout.strip()

# Starts a program and writes its time in seconds and its peak resident memory in KB to a file. It is this small
# because a new process counts the memory of the one that started it, until it loads its own program.
LAUNCH = os.path.join(TMP, "launch")
open(LAUNCH + ".c", "w").write("""
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
int main(int argc, char **argv) {
    struct timespec a, b;
    struct rusage r;
    int status;
    clock_gettime(CLOCK_MONOTONIC, &a);
    pid_t p = fork();
    if (p == 0) { execv(argv[2], argv + 2); _exit(127); }
    wait4(p, &status, 0, &r);
    clock_gettime(CLOCK_MONOTONIC, &b);
    FILE *f = fopen(argv[1], "w");
#ifdef __APPLE__
    r.ru_maxrss /= 1024; // bytes on macOS, KB elsewhere
#endif
    fprintf(f, "%.6f %ld\\n", (b.tv_sec - a.tv_sec) + (b.tv_nsec - a.tv_nsec) * 1e-9, r.ru_maxrss);
    fclose(f);
    return WIFEXITED(status) ? WEXITSTATUS(status) : 1;
}""")
sh(["cc", "-O2", LAUNCH + ".c", "-o", LAUNCH])

def run(exe, threads=None):
    """seconds, peak memory in KB, output; exe is a path or a command list"""
    env = {**os.environ, **({"FLEDGE_THREADS": threads} if threads else {})}
    exe = [shutil.which(exe[0]) or exe[0], *exe[1:]] if isinstance(exe, list) else [exe]
    native.check(exe)
    r = subprocess.run([LAUNCH, LAUNCH + ".out", *exe], capture_output=True, text=True, env=env)
    if r.returncode:
        sys.exit(f"{exe}: exit code {r.returncode}\n{r.stderr}")
    t, kb = open(LAUNCH + ".out").read().split()
    return float(t), int(kb), r.stdout.strip()

import native
from marks import LEGEND, mark_row  # 🟢 best and 🔴 worst value of each row

from marks import TOL
import charts

def noise(runs):
    """spread between the quartiles of repeated runs, relative to their median"""
    q = statistics.quantiles(runs, n=4) if len(runs) >= 2 else [0, 1, 0]
    m = statistics.median(runs)
    return (q[2] - q[0]) / m if m else 0

def table(title, rows, cols, unit, spread=None, chart=None, unit_name=""):
    """spread: {row name: {col: relative noise}}; values within max(3%, noise) of each other are a tie.
    chart: a file name; then bench/charts/<chart>.svg is written too."""
    print(f"\n### {title}\n\n{LEGEND}\n")
    if chart:
        os.makedirs(os.path.join(HERE, "charts"), exist_ok=True)
        cap = f"{platform.machine()} {platform.system()}, {time.strftime('%Y-%m-%d')}"
        open(os.path.join(HERE, "charts", chart + ".svg"), "w").write(
            charts.svg(title, [(n, {c: v[c] * unit for c in v}) for n, v in rows], cols, unit_name, cap))
        print(f"![{title}](bench/charts/{chart}.svg)\n")
    print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for name, vals in rows:
        tol = max([TOL] + [x for x in (spread or {}).get(name, {}).values()])
        print(f"| {name} | " + " | ".join(mark_row([f"{vals[c] * unit:.3g}" if c in vals else "–" for c in cols], tol=tol)) + " |")

def scripting():
    """--scripting: the programs run from source, compile time included. Runtimes not installed are left out.
    PYTHON, RUBY, LUA (5.4) and FLEDGE_INTERP (a fledge with run --interpret) pick other executables."""
    php = ["php", "-d", "memory_limit=-1", "-d", "opcache.enable_cli=1"]
    fi = os.environ.get("FLEDGE_INTERP", FLEDGE)
    rts = {  # column: (command, file extension)
        "Fledge run": ([FLEDGE, "run"], "fdg"),
        "Fledge interp": ([fi, "run", "--interpret"], "fdg"),
        "Node.js": (["node"], "js"),
        "Bun": (["bun"], "js"),
        "Deno": (["deno", "run"], "js"),
        "PHP": (php + ["-d", "opcache.jit=disable"], "php"),
        "PHP JIT": (php + ["-d", "opcache.jit=tracing", "-d", "opcache.jit_buffer_size=64M"], "php"),
        "Python": ([os.environ.get("PYTHON", "python3")], "py"),
        "PyPy": (["pypy3"], "py"),
        "Ruby YJIT": ([os.environ.get("RUBY", "ruby"), "--yjit"], "rb"),
        "Lua 5.4": ([os.environ.get("LUA", "lua5.4")], "lua"),
        "LuaJIT": (["luajit"], "lua"),
    }
    cols = list(rts)
    hello = lambda c, e: [*c, os.path.join(HERE, "hello", "hello." + e)]
    rts = {k: v for k, v in rts.items() if shutil.which(v[0][0])
           and subprocess.run(hello(*v), capture_output=True, text=True).stdout.strip() == "hello"}
    times, memory, spreads = [], [], {}
    names = [a for a in ARGS if not a.isdigit()]
    for b in names or [*BENCH, "hello"]:
        runs = 20 if b == "hello" else RUNS
        t, kb, out = {}, {}, {}
        for _ in range(runs):        # interleaved, so slow moments hit everyone
            for k, (c, e) in rts.items():
                s, m, o = run([*c, os.path.join(HERE, b, f"{b}.{e}")])
                t.setdefault(k, []).append(s)
                kb.setdefault(k, []).append(m)
                out[k] = o
        if len(set(out.values())) != 1:
            sys.exit(f"{b}: outputs differ: {out}")
        print(f"{b}: " + ", ".join(f"{k} {statistics.median(v):.3g} s" for k, v in t.items()), file=sys.stderr, flush=True)
        name = "hello world" if b == "hello" else b
        spreads[name] = {k: noise(v) for k, v in t.items()}
        times.append((name, {k: statistics.median(v) for k, v in t.items()}))
        memory.append((name, {k: statistics.median(v) for k, v in kb.items()}))
    hello = [r for r in times if r[0] == "hello world"]
    table(f"Run time from source, seconds (median of {RUNS})", [r for r in times if r not in hello], cols, 1, spreads, "scripting-run-time", " s")
    table("Start-up: hello world, milliseconds (median of 20)", hello, cols, 1000, spreads, "scripting-startup", " ms")
    table("Peak memory, MB", memory, cols, 1 / 1024, chart="scripting-memory", unit_name=" MB")

if SCRIPTING:
    scripting()
    sys.exit()

times, memory, sizes, spreads = [], [], [], {}
for b in [] if BUILD_ONLY else BENCH:
    src, exe, out, t, kb = os.path.join(HERE, b, b), {}, {}, {}, {}
    for lang in cmds("", ""):
        x = os.path.join(TMP, b + lang.replace(" ", ""))
        if lang in ASM_SRC and not ({"ASM x86": ASM_X86}.get(lang, ASM_ARM) and os.path.exists(src + ASM_SRC[lang])):
            continue
        for c in cmds(src, x)[lang]:
            sh(c)
        exe[lang] = x
    for _ in range(RUNS):            # interleaved, so slow moments hit everyone
        for lang in [*exe, ONE]:
            s, m, o = run(exe[lang], None) if lang != ONE else run(exe["fledge --release"], "1")
            t.setdefault(lang, []).append(s)
            kb.setdefault(lang, []).append(m)
            out[lang] = o
    if len(set(out.values())) != 1:
        sys.exit(f"{b}: outputs differ: {out}")
    spread = {k: noise(v) for k, v in t.items()}
    t = {k: STAT(v) for k, v in t.items()}
    kb = {k: STAT(v) for k, v in kb.items()}
    size = {k: os.path.getsize(x) for k, x in exe.items()}
    best = min(["c clang", "c gcc"], key=t.get)
    print(f"{b}: C with clang {t['c clang']:.3g} s, with gcc {t['c gcc']:.3g} s", file=sys.stderr, flush=True)
    for d in (t, kb, size):
        d["c"] = d[best]
    spread["c"] = spread[best]
    times.append((b, t))
    spreads[b] = spread
    memory.append((b, kb))
    sizes.append((b, size))
if not BUILD_ONLY:
    table(f"Run time, seconds ({STAT_NAME} of {RUNS})", times, COLS, 1, spreads, "run-time", " s")
if not BUILD_ONLY:
    table("Peak memory, MB", memory, COLS, 1 / 1024, chart="memory", unit_name=" MB")
if not BUILD_ONLY:
    table("Size of the built program, KB", sizes, [c for c in COLS if c != ONE], 1 / 1024, chart="size", unit_name=" KB")

# Compile time of bench/big: minidb, a small in-memory database of about 3000 lines in several files, the same
# program in every language. C and C++ compile (or check) their files at the same time, as `make -j` would,
# then link. Fledge: the first optimised build starts with an empty cache of object files.
BIG = os.path.join(HERE, "big")
EXT = {"fledge": "fdg", "rust": "rs", "c": "c", "c++": "cpp"}

def parallel(cmds):
    ps = [subprocess.Popen(c, stderr=subprocess.PIPE) for c in cmds]
    for p in ps:
        if p.wait():
            sys.exit(p.stderr.read().decode())

def compile_parallel(cc, files, flags, out):
    """compile each file at the same time, then link; like make -j"""
    parallel([[cc, *flags, "-c", f, "-o", f + ".o"] for f in files])
    subprocess.run([cc, *[f + ".o" for f in files], "-o", out], check=True)

def big_bench():
    work = os.path.join(TMP, "big")
    shutil.copytree(BIG, work)
    d = {l: os.path.join(work, e) for l, e in EXT.items()}
    files = {l: sorted(os.path.join(d[l], f) for f in os.listdir(d[l]) if f.endswith("." + EXT[l])) for l in d}
    lines = {l: sum(open(f).read().count("\n") for f in files[l] + [f for f in (os.path.join(d[l], x) for x in os.listdir(d[l])) if f.endswith((".h", ".hpp"))]) for l in d}
    out = {l: os.path.join(TMP, "big-" + e) for l, e in EXT.items()}
    main = {"fledge": os.path.join(d["fledge"], "main.fdg"), "rust": os.path.join(d["rust"], "main.rs")}
    cache = os.path.join(TMP, "fledge-cache")
    R = ["rustc", "--edition=2021"]
    C, CPP = ["-std=c11", "-w"], ["-std=c++17", "-w"]
    fl = lambda *a, cache=cache: (lambda: subprocess.run([FLEDGE, *a], check=True, capture_output=True, env={**os.environ, "FLEDGE_CACHE": cache}))
    def cold():
        shutil.rmtree(cache, ignore_errors=True)
        fl("build", "--release", main["fledge"], "-o", out["fledge"])()
    run = lambda c: (lambda: subprocess.run(c, check=True, capture_output=True))
    edits = [0]
    def edit(l):
        """a new function at the end of the report file, so that one file must be compiled again"""
        edits[0] += 1
        n = edits[0]
        f = os.path.join(d[l], "report." + EXT[l])
        add = {"fledge": f"\nfn edit{n}() -> int {{\n    return {n}\n}}\n", "rust": f"\n#[allow(dead_code)]\npub fn edit{n}() -> i32 {{\n    {n}\n}}\n",
               "c": f"\nint report_edit{n}(void) {{ return {n}; }}\n", "c++": f"\nint report_edit{n}() {{ return {n}; }}\n"}[l]
        open(f, "a").write(add)
        return f
    inc = os.path.join(TMP, "rust-inc")
    modes = {
        "check only": {"fledge": run([FLEDGE, "check", main["fledge"]]), "rust": run(R + ["--emit=metadata", main["rust"], "-o", out["rust"] + ".rmeta"]),
                       "c": lambda: parallel([["clang", *C, "-fsyntax-only", f] for f in files["c"]]),
                       "c++": lambda: parallel([["clang++", *CPP, "-fsyntax-only", f] for f in files["c++"]])},
        "debug build": {"fledge": run([FLEDGE, "build", main["fledge"], "-o", out["fledge"]]), "rust": run(R + [main["rust"], "-o", out["rust"]]),
                        "c": lambda: compile_parallel("clang", files["c"], C + ["-O0"], out["c"]),
                        "c++": lambda: compile_parallel("clang++", files["c++"], CPP + ["-O0"], out["c++"])},
        "optimised build": {"fledge": cold, "rust": run(R + ["-Copt-level=3", main["rust"], "-o", out["rust"]]),
                            "c": lambda: compile_parallel("clang", files["c"], C + ["-O3"], out["c"]),
                            "c++": lambda: compile_parallel("clang++", files["c++"], CPP + ["-O3"], out["c++"])},
        "optimised build again, nothing changed": {"fledge": fl("build", "--release", main["fledge"], "-o", out["fledge"]),
                            "rust": run(R + ["-Copt-level=3", "-Cincremental=" + inc, main["rust"], "-o", out["rust"]])},
        "optimised build after a change in one file": {
            "fledge": lambda: (edit("fledge"), fl("build", "--release", main["fledge"], "-o", out["fledge"])()),
            "rust": lambda: (edit("rust"), run(R + ["-Copt-level=3", "-Cincremental=" + inc, main["rust"], "-o", out["rust"]])()),
            "c": lambda: (lambda f: (run(["clang", *C, "-O3", "-c", f, "-o", f + ".o"])(), run(["clang", *[x + ".o" for x in files["c"]], "-o", out["c"]])()))(edit("c")),
            "c++": lambda: (lambda f: (run(["clang++", *CPP, "-O3", "-c", f, "-o", f + ".o"])(), run(["clang++", *[x + ".o" for x in files["c++"]], "-o", out["c++"]])()))(edit("c++"))},
    }
    def timed(f):
        t = time.perf_counter()
        f()
        return time.perf_counter() - t
    rows = []
    for m, ls in modes.items():
        vals = {}
        for l, f in ls.items():
            if "nothing changed" in m or "one file" in m:
                (fl("build", "--release", main["fledge"], "-o", out["fledge"]) if l == "fledge" else
                 run(R + ["-Copt-level=3", "-Cincremental=" + inc, main["rust"], "-o", out["rust"]]) if l == "rust" else (lambda: None))()
            vals[l] = statistics.median(timed(f) for _ in range(RUNS))
        rows.append((m, vals))
        if m == "optimised build":
            o = {sh([out[l]])[1] for l in out}
            if len(o) != 1:
                sys.exit("big program: outputs differ")
            rows.append(("run time of the optimised program", {l: statistics.median(timed(run([out[l]])) for _ in range(RUNS)) for l in out}))
    note = ", ".join(f"{lines[l]} lines of {l}" for l in out)
    table(f"Build time of bench/big, milliseconds ({note}; median of {RUNS})", rows, ["fledge", "rust", "c", "c++"], 1000, chart="compile-time", unit_name=" ms")

big_bench()
shutil.rmtree(TMP, ignore_errors=True)
