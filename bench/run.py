#!/usr/bin/env python3
"""Compare Fledge with Rust, C, C++ and hand-written assembly: run time, peak memory, binary size, build time.

Every program computes the same answer; the script stops if any output differs.
Usage: bench/run.py [runs] [PROGRAM...] [--native] [--build-time] [--min] [--no-langs] [--save]      (needs rustc, clang, clang++, gcc; nasm for the x86-64 assembly)
       bench/run.py [runs] --scripting [NAME...]   Fledge as a scripting language, against Node.js, PHP, Python, Ruby, Lua...
       bench/run.py --modules [NAME...] [runs]   benchmarks of standard modules, see bench/modules/README.md
       bench/run.py --threads [runs]             parallel, spawn and channels, see bench/threads/README.md
C is built with both clang and gcc; the tables show the faster one. With --native every compiler may use
all instructions of this machine. --build-time: only the build times of bench/big. --min: the best run
instead of the median, for a busy machine. --save: also writes the numbers into bench/programs.json; then
python3 bench/charts.py makes the tables of bench/README.md and the summary charts from them. C#, Java, Kotlin, Go, Swift and Zig (bench/langs.py) are built
and run too when installed; --no-langs leaves them out.
"""
import os, platform, shutil, statistics, subprocess, sys, tempfile, time

if "--modules" in sys.argv:  # benchmarks of standard modules: bench/run.py --modules [NAME...] [runs]
    sys.exit(subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "modules", "run.py"),
                             *[a for a in sys.argv[1:] if a != "--modules"]]).returncode)

if "--threads" in sys.argv:  # bench/run.py --threads [runs] [--rust-only]
    sys.exit(subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "threads", "bench.py"),
                             *[a for a in sys.argv[1:] if a != "--threads"]]).returncode)

import builds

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

# Starts a program and writes its time in seconds, its peak resident memory in KB and the energy its threads took
# from the CPU in joules (macOS, as its kernel counts it per process; elsewhere 0) to a file. It is this small
# because a new process counts the memory of the one that started it, until it loads its own program.
LAUNCH = os.path.join(TMP, "launch")
open(LAUNCH + ".c", "w").write("""
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include "clock.h"
#include <unistd.h>
#ifdef __APPLE__
#include <libproc.h>
#endif
int main(int argc, char **argv) {
    struct timespec a, b;
    struct rusage r;
    int status;
    double joules = 0;
    clock_gettime(STEADY, &a);
    pid_t p = fork();
    if (p == 0) { execv(argv[2], argv + 2); _exit(127); }
#if defined(__APPLE__) && defined(RUSAGE_INFO_V6)
    siginfo_t si;
    struct rusage_info_v6 e;
    waitid(P_PID, (id_t)p, &si, WEXITED | WNOWAIT); // the counters of an ended process stay until wait4
    if (proc_pid_rusage(p, RUSAGE_INFO_V6, (rusage_info_t *)&e) == 0) joules = (double)e.ri_energy_nj * 1e-9;
#endif
    wait4(p, &status, 0, &r);
    clock_gettime(STEADY, &b);
    FILE *f = fopen(argv[1], "w");
#ifdef __APPLE__
    r.ru_maxrss /= 1024; // bytes on macOS, KB elsewhere
#endif
    fprintf(f, "%.6f %ld %.6f\\n", (b.tv_sec - a.tv_sec) + (b.tv_nsec - a.tv_nsec) * 1e-9, r.ru_maxrss, joules);
    fclose(f);
    return WIFEXITED(status) ? WEXITSTATUS(status) : 1;
}""")
sh(["cc", "-O2", "-I", HERE, LAUNCH + ".c", "-o", LAUNCH])

def run(exe, threads=None):
    """seconds, peak memory in KB, joules, output; exe is a path or a command list"""
    env = {**os.environ, **({"FLEDGE_THREADS": threads} if threads else {})}
    exe = [shutil.which(exe[0]) or exe[0], *exe[1:]] if isinstance(exe, list) else [exe]
    native.check(exe)
    r = subprocess.run([LAUNCH, LAUNCH + ".out", *exe], capture_output=True, text=True, env=env)
    if r.returncode:
        sys.exit(f"{exe}: exit code {r.returncode}\n{r.stderr}")
    t, kb, joules = open(LAUNCH + ".out").read().split()
    return float(t), int(kb), float(joules), r.stdout.strip()

import native
from samples import checked_times, record
from marks import LEGEND, mark_row  # 🟢 best and 🔴 worst value of each row

from marks import TOL
import charts
import langs

# the other major compiled languages (bench/langs.py): C#, C# AOT, Java, Kotlin, Go, Swift, Zig, Zig fast
LANGS = [] if "--no-langs" in sys.argv or SCRIPTING else langs.available(langs.COLS + ["Zig fast"])
REF = ["fledge --release", "rust", "c"]  # shown next to them in their own tables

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
        print(f"![{title}](charts/{chart}.svg)\n")
    print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for name, vals in rows:
        tol = max([TOL] + [x for c, x in (spread or {}).get(name, {}).items() if c in cols])
        print(f"| {name} | " + " | ".join(mark_row([f"{vals[c] * unit:.3g}" if c in vals else "–" for c in cols], tol=tol)) + " |")

LOAD = os.getloadavg()[0]

def save(section, programs, **metrics):
    """--save: the measured programs replace their old values in bench/programs.json; other programs, and columns that this
    run did not measure (Zero, from bench/zero), stay"""
    if "--save" not in sys.argv:
        return
    import json, re, summary
    names = {"fledge --release": "Fledge release", ONE: "Fledge release, 1 thread", "fledge": "Fledge fast", "rust": "Rust", "c": "C", "c++": "C++"}
    path = os.path.join(HERE, "programs.json")
    d = json.load(open(path))
    part, done = d[section], set()
    for metric, (rows, scale) in metrics.items():
        for name, vals in rows:
            name = "hello" if name == "hello world" else name
            done.add(name)
            old = part.setdefault(metric, {}).setdefault(name, {})
            for k, v in vals.items():
                if k in ("c clang", "c gcc"):
                    continue
                k = names.get(k, k)
                for other in [o for o in old if o != k and re.sub(r" [\d.]+$", "", o) == re.sub(r" [\d.]+$", "", k)]:
                    del old[other]  # "Lua 5.4" and "Lua 5.5" are one column
                old[k] = float(f"{v * scale:.4g}")
    mac = platform.system() == "Darwin"
    cpu = sh(["sysctl", "-n", "machdep.cpu.brand_string"])[1] if mac else platform.processor()
    system = f"macOS {platform.mac_ver()[0]}" if mac else platform.system()
    how = f"{time.strftime('%d %B %Y').lstrip('0')}, load {LOAD:.0f}-{os.getloadavg()[0]:.0f}, {'best' if MIN and section == 'compiled' else 'median'} of {RUNS}"
    if done >= set(programs):
        part["measured"] = f"{cpu}, {system}, {how}"
        part.pop("again", None)
    else:  # only some programs: the text under the charts names them
        part.setdefault("again", {}).update({n: how for n in sorted(done)})
    open(path, "w").write(summary.dump(d) + "\n")

def lua_version(lua):
    r = subprocess.run([lua, "-v"], capture_output=True, text=True) if shutil.which(lua) else None
    return ".".join((r.stdout + r.stderr).split()[1].split(".")[:2]) if r else "5.4"

def scripting():
    """--scripting: the programs run from source, compile time included. Runtimes not installed are left out.
    PYTHON, RUBY, LUA (5.4) and FLEDGE_INTERP (a fledge with run --interpret) pick other executables."""
    php = ["php", "-d", "memory_limit=-1", "-d", "opcache.enable_cli=1"]
    fi = os.environ.get("FLEDGE_INTERP", FLEDGE)
    lua = os.environ.get("LUA", "lua5.4")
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
        f"Lua {lua_version(lua)}": ([lua], "lua"),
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
                s, m, _, o = run([*c, os.path.join(HERE, b, f"{b}.{e}")])
                t.setdefault(k, []).append(s)
                kb.setdefault(k, []).append(m)
                record(out, k, o, b)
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
    save("scripting", [*BENCH, "hello"], time_s=(times, 1), memory_mb=(memory, 1 / 1024), noise=(list(spreads.items()), 1))

if SCRIPTING:
    scripting()
    sys.exit()

times, memory, sizes, spreads, energy, espreads = [], [], [], {}, [], {}
PICK = [a for a in ARGS if a in BENCH]  # bench/run.py 5 sort text: only these programs (and no build times)
for b in [] if BUILD_ONLY else PICK or BENCH:
    src, exe, out, t, kb, jl = os.path.join(HERE, b, b), {}, {}, {}, {}, {}
    for lang in cmds("", ""):
        x = os.path.join(TMP, b + lang.replace(" ", ""))
        if lang in ASM_SRC and not ({"ASM x86": ASM_X86}.get(lang, ASM_ARM) and os.path.exists(src + ASM_SRC[lang])):
            continue
        for c in cmds(src, x)[lang]:
            if (r := builds.run(c, capture_output=True, text=True)).returncode:
                sys.exit(f"{' '.join(c)}\n{r.stdout}{r.stderr}")
        exe[lang] = x
    lsize = {}
    for lang in LANGS:
        p = langs.source(lang, src)
        if p:
            built = langs.build(lang, p, os.path.join(TMP, b + "-" + lang.replace(" ", "").replace("#", "s")))
            exe[lang], lsize[lang] = built.cmd, built.size
    for i in range(RUNS + 1):        # interleave and exclude the first launch of each binary
        for lang in [*exe, ONE]:
            s, m, j, o = run(exe[lang], None) if lang != ONE else run(exe["fledge --release"], "1")
            record(out, lang, o, b)
            if i == 0:
                continue
            t.setdefault(lang, []).append(s)
            kb.setdefault(lang, []).append(m)
            jl.setdefault(lang, []).append(j)
    if len(set(out.values())) != 1:
        sys.exit(f"{b}: outputs differ: {out}")
    spread = {k: noise(v) for k, v in t.items()}
    espread = {k: noise(v) for k, v in jl.items()}
    jl = {k: STAT(v) for k, v in jl.items()}
    t = {k: STAT(v) for k, v in t.items()}
    kb = {k: STAT(v) for k, v in kb.items()}
    size = {k: lsize[k] if k in lsize else os.path.getsize(x) for k, x in exe.items()}
    best = min(["c clang", "c gcc"], key=t.get)
    print(f"{b}: C with clang {t['c clang']:.3g} s, with gcc {t['c gcc']:.3g} s", file=sys.stderr, flush=True)
    for d in (t, kb, size, jl):
        d["c"] = d[best]
    spread["c"] = spread[best]
    espread["c"] = espread[best]
    energy.append((b, jl))
    espreads[b] = espread
    times.append((b, t))
    spreads[b] = spread
    memory.append((b, kb))
    sizes.append((b, size))
if not BUILD_ONLY:
    table(f"Run time, seconds ({STAT_NAME} of {RUNS})", times, COLS, 1, spreads, "run-time", " s")
    table("Peak memory, MB", memory, COLS, 1 / 1024, chart="memory", unit_name=" MB")
    table("Size of the built program, KB", sizes, [c for c in COLS if c != ONE], 1 / 1024, chart="size", unit_name=" KB")
HAS_ENERGY = any(v for _, r in energy for v in r.values())
if HAS_ENERGY:
    table(f"CPU energy, joules ({STAT_NAME} of {RUNS})", energy, COLS, 1, espreads, "energy", " J")
if not BUILD_ONLY and LANGS:  # the same runs, Fledge next to the other major compiled languages
    table(f"Other languages: run time, seconds ({STAT_NAME} of {RUNS})", times, REF + LANGS, 1, spreads, "langs-run-time", " s")
    if HAS_ENERGY:
        table(f"Other languages: CPU energy, joules ({STAT_NAME} of {RUNS})", energy, REF + LANGS, 1, espreads, "langs-energy", " J")
    table("Other languages: peak memory, MB", memory, REF + LANGS, 1 / 1024, chart="langs-memory", unit_name=" MB")
    table("Other languages: size of the built program, KB (C# and Java/Kotlin: without the runtime)", sizes, REF + LANGS, 1 / 1024, chart="langs-size", unit_name=" KB")

if not BUILD_ONLY:
    save("compiled", BENCH, time_s=(times, 1), memory_mb=(memory, 1 / 1024), size_kb=(sizes, 1 / 1024), noise=(list(spreads.items()), 1))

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
    command = lambda c: (lambda: subprocess.run(c, check=True, capture_output=True))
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
        "check only": {"fledge": command([FLEDGE, "check", main["fledge"]]), "rust": command(R + ["--emit=metadata", main["rust"], "-o", out["rust"] + ".rmeta"]),
                       "c": lambda: parallel([["clang", *C, "-fsyntax-only", f] for f in files["c"]]),
                       "c++": lambda: parallel([["clang++", *CPP, "-fsyntax-only", f] for f in files["c++"]])},
        "debug build": {"fledge": command([FLEDGE, "build", main["fledge"], "-o", out["fledge"]]), "rust": command(R + [main["rust"], "-o", out["rust"]]),
                        "c": lambda: compile_parallel("clang", files["c"], C + ["-O0"], out["c"]),
                        "c++": lambda: compile_parallel("clang++", files["c++"], CPP + ["-O0"], out["c++"])},
        "optimised build": {"fledge": cold, "rust": command(R + ["-Copt-level=3", main["rust"], "-o", out["rust"]]),
                            "c": lambda: compile_parallel("clang", files["c"], C + ["-O3"], out["c"]),
                            "c++": lambda: compile_parallel("clang++", files["c++"], CPP + ["-O3"], out["c++"])},
        "optimised build again, nothing changed": {"fledge": fl("build", "--release", main["fledge"], "-o", out["fledge"]),
                            "rust": command(R + ["-Copt-level=3", "-Cincremental=" + inc, main["rust"], "-o", out["rust"]])},
        "optimised build after a change in one file": {
            "fledge": lambda: (edit("fledge"), fl("build", "--release", main["fledge"], "-o", out["fledge"])()),
            "rust": lambda: (edit("rust"), command(R + ["-Copt-level=3", "-Cincremental=" + inc, main["rust"], "-o", out["rust"]])()),
            "c": lambda: (lambda f: (command(["clang", *C, "-O3", "-c", f, "-o", f + ".o"])(), command(["clang", *[x + ".o" for x in files["c"]], "-o", out["c"]])()))(edit("c")),
            "c++": lambda: (lambda f: (command(["clang++", *CPP, "-O3", "-c", f, "-o", f + ".o"])(), command(["clang++", *[x + ".o" for x in files["c++"]], "-o", out["c++"]])()))(edit("c++"))},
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
                 command(R + ["-Copt-level=3", "-Cincremental=" + inc, main["rust"], "-o", out["rust"]]) if l == "rust" else (lambda: None))()
            vals[l] = statistics.median(timed(f) for _ in range(RUNS))
        rows.append((m, vals))
        if m == "optimised build":
            want = sh([out["rust"]])[1]
            rows.append(("run time of the optimised program", {l: statistics.median(checked_times(run, exe, want, RUNS))
                                                              for l, exe in out.items()}))
    note = ", ".join(f"{lines[l]} lines of {l}" for l in out)
    table(f"Build time of bench/big, milliseconds ({note}; median of {RUNS})", rows, ["fledge", "rust", "c", "c++"], 1000, chart="compile-time", unit_name=" ms")
    return rows

def big_langs(ref_rows):
    """build times of minidb in the other major compiled languages, with Fledge and Rust from big_bench.
    Each timed command runs after an untimed step that sets up its state (a clean output folder, a warm cache)."""
    work = os.path.join(TMP, "big-langs")
    shutil.copytree(BIG, work)
    L = lambda l: [c for c in LANGS if c == l]
    J = os.path.join(langs.JAVA_HOME, "bin")
    D = {l: os.path.join(work, d) for l, d in {"C#": "cs", "C# AOT": "cs", "Java": "java", "Kotlin": "kt", "Go": "go", "Swift": "swift", "Zig": "zig"}.items()}
    srcs = lambda l, ext: sorted(os.path.join(D[l], f) for f in os.listdir(D[l]) if f.endswith("." + ext))
    out = lambda l, k: os.path.join(TMP, "bl-" + l.replace("#", "s").replace(" ", "") + "-" + k)
    def go(cmd, cwd=None):
        r = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, env=langs.ENV)
        if r.returncode:
            sys.exit(f"{' '.join(cmd)}\n{r.stdout[-2000:]}{r.stderr[-2000:]}")
    edits = [0]
    def edit(l):
        edits[0] += 1
        n = edits[0]
        f, add = {"C#": ("report.cs", f"\nstatic class Edit{n} {{ public static int Value() => {n}; }}\n"),
                  "Java": ("Report.java", f"\nfinal class Edit{n} {{ static int value() {{ return {n}; }} }}\n"),
                  "Kotlin": ("report.kt", f"\nfun edit{n}() = {n}\n"), "Go": ("report.go", f"\nfunc edit{n}() int {{ return {n} }}\n"),
                  "Swift": ("report.swift", f"\nfunc edit{n}() -> Int {{ {n} }}\n"), "Zig": ("report.zig", f"\npub fn edit{n}() i32 {{\n    return {n};\n}}\n")}[l.replace(" AOT", "")]
        open(os.path.join(D[l], f), "a").write(add)
    def rm(*ps):
        for p in ps:
            shutil.rmtree(p, ignore_errors=True)
    nop = lambda: None
    cs = lambda l, *a: ["dotnet", "build" if l == "C#" else "publish", D[l], "--no-restore", "-c", "Release", *(["-p:PublishAot=true", "-o", out(l, "o")] if l == "C# AOT" else []), *a]
    jc = lambda l, *a: [os.path.join(J, "javac"), "-proc:none", *a]
    kc = ["kotlinc", "-nowarn", "-jvm-target", "25"]
    ksrc = lambda: srcs("Kotlin", "kt")
    zb = lambda mode, cache, *a: ["zig", "build-exe", os.path.join(D["Zig"], "main.zig"), "--cache-dir", cache, *a] + (["-O", mode, f"-femit-bin={out('Zig', 'o')}"] if mode else ["-fno-emit-bin"])
    zfresh = lambda: (rm(out("Zig", "cache")))
    zbuild = ["zig", "build", "--build-file", os.path.join(D["Zig"], "build.zig"), "-Doptimize=ReleaseSafe", "--cache-dir", out("Zig", "bcache"), "--prefix", out("Zig", "prefix")]
    gotouch = lambda: open(os.path.join(D["Go"], "main.go"), "a").write("\n// rebuild\n")
    # mode -> language -> (untimed set-up, timed command)
    modes = {
        "check only": {
            "C#": (lambda: rm(os.path.join(D["C#"], "obj", "Debug")), lambda: go(["dotnet", "build", D["C#"], "--no-restore", "-c", "Debug", "-p:ProduceOnlyReferenceAssembly=true", "-o", out("C#", "c")])),
            "Java": (lambda: rm(out("Java", "c")), lambda: go(jc("Java", "-XDshould-stop.ifNoError=FLOW", "-d", out("Java", "c"), *srcs("Java", "java")))),
            "Go": (gotouch, lambda: go(["go", "vet", "."], D["Go"])),
            "Swift": (nop, lambda: go(["swiftc", "-typecheck", *srcs("Swift", "swift")])),
            "Zig": (zfresh, lambda: go(zb(None, out("Zig", "cache")))),
        },
        "debug build": {
            "C#": (lambda: rm(os.path.join(D["C#"], "obj", "Debug"), os.path.join(D["C#"], "bin", "Debug")), lambda: go(["dotnet", "build", D["C#"], "--no-restore", "-c", "Debug", "-o", out("C#", "d")])),
            "Java": (lambda: rm(out("Java", "d")), lambda: go(jc("Java", "-g", "-d", out("Java", "d"), *srcs("Java", "java")))),
            "Kotlin": (lambda: rm(out("Kotlin", "d")), lambda: go(kc + [*ksrc(), "-d", out("Kotlin", "d")])),
            "Go": (gotouch, lambda: go(["go", "build", "-gcflags=-N -l", "-o", out("Go", "d"), "."], D["Go"])),
            "Swift": (nop, lambda: go(["swiftc", "-Onone", *srcs("Swift", "swift"), "-o", out("Swift", "d")])),
            "Zig": (zfresh, lambda: go(zb("Debug", out("Zig", "cache")))),
        },
        "optimised build": {
            "C#": (lambda: rm(os.path.join(D["C#"], "obj", "Release"), os.path.join(D["C#"], "bin", "Release")), lambda: go(cs("C#"))),
            "C# AOT": (lambda: rm(os.path.join(D["C#"], "obj", "Release"), os.path.join(D["C#"], "bin", "Release"), out("C# AOT", "o")), lambda: go(cs("C# AOT"))),
            "Java": (lambda: rm(out("Java", "o")), lambda: (go(jc("Java", "-d", out("Java", "o"), *srcs("Java", "java"))),
                                                            go([os.path.join(J, "jar"), "--create", "--file", out("Java", "o") + ".jar", "-C", out("Java", "o"), "."]))),
            "Kotlin": (lambda: rm(out("Kotlin", "o")), lambda: go(kc + [*ksrc(), "-d", out("Kotlin", "o")])),
            "Go": (gotouch, lambda: go(["go", "build", "-trimpath", "-o", out("Go", "o"), "."], D["Go"])),
            "Swift": (nop, lambda: go(["swiftc", "-O", *srcs("Swift", "swift"), "-o", out("Swift", "o")])),
            "Zig": (zfresh, lambda: go(zb("ReleaseSafe", out("Zig", "cache")))),
        },
        "optimised build again, nothing changed": {
            "C#": (lambda: go(cs("C#")), lambda: go(cs("C#"))),
            "C# AOT": (lambda: go(cs("C# AOT")), lambda: go(cs("C# AOT"))),
            "Go": (lambda: go(["go", "build", "-trimpath", "-o", out("Go", "o"), "."], D["Go"]), lambda: go(["go", "build", "-trimpath", "-o", out("Go", "o"), "."], D["Go"])),
            # zig build-exe keeps no result between runs; the build system (bench/big/zig/build.zig) does
            "Zig": (lambda: go(zbuild), lambda: go(zbuild)),
        },
        "optimised build after a change in one file": {
            "C#": (lambda: (go(cs("C#")), edit("C#")), lambda: go(cs("C#"))),
            "C# AOT": (lambda: (go(cs("C# AOT")), edit("C# AOT")), lambda: go(cs("C# AOT"))),
            "Java": (lambda: (go(jc("Java", "-d", out("Java", "o"), *srcs("Java", "java"))), edit("Java")),
                     lambda: (go(jc("Java", "-cp", out("Java", "o"), "-d", out("Java", "o"), os.path.join(D["Java"], "Report.java"))),
                              go([os.path.join(J, "jar"), "--create", "--file", out("Java", "o") + ".jar", "-C", out("Java", "o"), "."]))),
            "Kotlin": (lambda: (go(kc + [*ksrc(), "-d", out("Kotlin", "o")]), edit("Kotlin")),
                       lambda: go(kc + [os.path.join(D["Kotlin"], "report.kt"), "-cp", out("Kotlin", "o"), "-d", out("Kotlin", "o")])),
            "Go": (lambda: (go(["go", "build", "-trimpath", "-o", out("Go", "o"), "."], D["Go"]), edit("Go")), lambda: go(["go", "build", "-trimpath", "-o", out("Go", "o"), "."], D["Go"])),
            "Swift": (lambda: edit("Swift"), lambda: go(["swiftc", "-O", *srcs("Swift", "swift"), "-o", out("Swift", "o")])),
            "Zig": (lambda: (go(zb("ReleaseSafe", out("Zig", "cache"))), edit("Zig")), lambda: go(zb("ReleaseSafe", out("Zig", "cache")))),
        },
    }
    lines = {l: sum(open(f).read().count("\n") for f in srcs(l, e)) for l, e in {"C#": "cs", "Java": "java", "Kotlin": "kt", "Go": "go", "Swift": "swift", "Zig": "zig"}.items() if L(l)}
    go(["dotnet", "restore", D["C#"], "-p:PublishAot=true"]) if L("C#") or L("C# AOT") else None
    rows = []
    for m, ls in modes.items():
        vals = {}
        for l, (prep, f) in ls.items():
            if not L(l):
                continue
            ts = []
            for _ in range(RUNS):
                prep()
                t = time.perf_counter()
                f()
                ts.append(time.perf_counter() - t)
            vals[l] = statistics.median(ts)
        rows.append((m, vals))
    # run time of the optimised program, built as everywhere else (bench/langs.py)
    want = sh([os.path.join(TMP, "big-rs")])[1]
    vals = {}
    for l in LANGS:
        if l == "Zig fast":
            continue
        b = langs.build(l, os.path.join(BIG, {"C#": "cs", "C# AOT": "cs", "Java": "java", "Kotlin": "kt", "Go": "go", "Swift": "swift", "Zig": "zig"}[l]), out(l, "run"))
        vals[l] = statistics.median(checked_times(run, b.cmd, want, RUNS))
    rows.append(("run time of the optimised program", vals))
    ref = {name: v for name, v in ref_rows}
    rows = [(m, {**{k: ref.get(m, {}).get(k) for k in ("fledge", "rust") if ref.get(m, {}).get(k) is not None}, **v}) for m, v in rows]
    note = ", ".join(f"{n} lines of {l}" for l, n in lines.items())
    table(f"Other languages: build time of bench/big, milliseconds ({note}; median of {RUNS})", rows, ["fledge", "rust", *[l for l in LANGS if l != "Zig fast"]], 1000, chart="langs-build-time", unit_name=" ms")

ref_rows = [] if PICK else big_bench()
if LANGS and not PICK:
    big_langs(ref_rows)
shutil.rmtree(TMP, ignore_errors=True)
