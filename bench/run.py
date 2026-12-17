#!/usr/bin/env python3
"""Compare Fledge with Rust, C, C++ and hand-written assembly: run time, peak memory, binary size, build time.

Every program computes the same answer; the script stops if any output differs.
Usage: bench/run.py [runs] [--native]      (needs rustc, clang, clang++, gcc; nasm for the x86-64 assembly)
       bench/run.py [runs] --scripting   Fledge as a scripting language, against Node.js, PHP, Python, Ruby, Lua...
       bench/run.py --modules [NAME...] [runs]   benchmarks of standard modules, see bench/modules/README.md
C is built with both clang and gcc; the tables show the faster one. With --native every compiler may use
all instructions of this machine.
"""
import os, platform, shutil, statistics, subprocess, sys, tempfile, time

if "--modules" in sys.argv:  # benchmarks of standard modules: bench/run.py --modules [NAME...] [runs]
    sys.exit(subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "modules", "run.py"),
                             *[a for a in sys.argv[1:] if a != "--modules"]]).returncode)

HERE = os.path.dirname(os.path.abspath(__file__))
FLEDGE = os.path.join(HERE, "..", "target", "release", "fledge")
NATIVE = "--native" in sys.argv
SCRIPTING = "--scripting" in sys.argv
ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
RUNS = int(ARGS[0]) if ARGS else 5 if SCRIPTING else 7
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
    r = subprocess.run([LAUNCH, LAUNCH + ".out", *exe], capture_output=True, text=True, env=env)
    if r.returncode:
        sys.exit(f"{exe}: exit code {r.returncode}\n{r.stderr}")
    t, kb = open(LAUNCH + ".out").read().split()
    return float(t), int(kb), r.stdout.strip()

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
    for b in [*BENCH, "hello"]:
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
    table(f"Run time from source, seconds (median of {RUNS})", times[:-1], cols, 1, spreads, "scripting-run-time", " s")
    table("Start-up: hello world, milliseconds (median of 20)", times[-1:], cols, 1000, spreads, "scripting-startup", " ms")
    table("Peak memory, MB", memory, cols, 1 / 1024, chart="scripting-memory", unit_name=" MB")

if SCRIPTING:
    scripting()
    sys.exit()

times, memory, sizes, spreads = [], [], [], {}
for b in BENCH:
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
    t = {k: statistics.median(v) for k, v in t.items()}
    kb = {k: statistics.median(v) for k, v in kb.items()}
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
table(f"Run time, seconds (median of {RUNS})", times, COLS, 1, spreads, "run-time", " s")
table("Peak memory, MB", memory, COLS, 1 / 1024, chart="memory", unit_name=" MB")
table("Size of the built program, KB", sizes, [c for c in COLS if c != ONE], 1 / 1024, chart="size", unit_name=" KB")

# compile time on a generated program: N small functions with loops and branches
def big(n):
    def gen(sig, arg, let, var, semi, loop, main):
        o = []
        for i in range(n):
            call = f"f{i-1}(x - 1)" if i else "x"
            o.append(sig.format(i) + f""" {{
    {let} a = x * {i % 13 + 2} + {i}{semi}
    {var} s = 0{semi}
    {loop} {{
        if (k + a) % 3 == 0 {{
            s += k * {i % 7 + 1}{semi}
        }} else {{
            s -= a{semi}
        }}
    }}
    if s > x {{
        return s - {call}{semi}
    }}
    return s + a{semi}
}}""")
        return "\n\n".join(o) + "\n\n" + main
    last = n - 1
    c = gen("static int32_t f{}(int32_t x)", "", "int32_t", "int32_t", ";", "for (int32_t k = 0; k < 10; k++)", "")
    c = c.replace("if (k + a) % 3 == 0 {", "if ((k + a) % 3 == 0) {").replace("if s > x {", "if (s > x) {")
    return {
        "fdg": gen("fn f{}(x: int) -> int", "", "let", "var", "", "for k in 0..10", f"fn main() {{\n    print(f{last}(5))\n}}\n"),
        "rs": gen("fn f{}(x: i32) -> i32", "", "let", "let mut", ";", "for k in 0..10i32", f"fn main() {{\n    println!(\"{{}}\", f{last}(5));\n}}\n"),
        "c": "#include <stdint.h>\n#include <stdio.h>\n" + c + f"int main(void) {{ printf(\"%lld\\n\", (long long)f{last}(5)); }}\n",
        "cpp": "#include <cstdint>\n#include <iostream>\n" + c + f"int main() {{ std::cout << f{last}(5) << \"\\n\"; }}\n",
    }

N = 2000
src, out = os.path.join(TMP, "big"), os.path.join(TMP, "bigout")
texts = big(N)
for ext, t in texts.items():
    open(f"{src}.{ext}", "w").write(t)
lines = texts["fdg"].count("\n")
R = ["rustc", "--edition=2021"]
modes = {
    "check only": {"fledge": [FLEDGE, "check", src + ".fdg"], "rust": R + ["--emit=metadata", src + ".rs", "-o", out + ".rmeta"],
                   "c": ["clang", "-fsyntax-only", src + ".c"], "c++": ["clang++", "-std=c++17", "-fsyntax-only", src + ".cpp"]},
    "debug build": {"fledge": [FLEDGE, "build", src + ".fdg", "-o", out + "t"], "rust": R + [src + ".rs", "-o", out + "r"],
                    "c": ["clang", "-O0", src + ".c", "-o", out + "c"], "c++": ["clang++", "-std=c++17", "-O0", src + ".cpp", "-o", out + "p"]},
    "optimised build": {"fledge": [FLEDGE, "build", "--release", src + ".fdg", "-o", out + "t"], "rust": R + ["-Copt-level=3", src + ".rs", "-o", out + "r"],
                        "c": ["clang", "-O3", src + ".c", "-o", out + "c"], "c++": ["clang++", "-std=c++17", "-O3", src + ".cpp", "-o", out + "p"]},
    "compile in memory and run": {"fledge": [FLEDGE, "run", src + ".fdg"]},
}
rows = []
for m, ls in modes.items():
    rows.append((m, {l: statistics.median(sh(c)[0] for _ in range(RUNS)) for l, c in ls.items()}))
    if "build" in m:
        o = {sh([out + x])[1] for x in "trcp"}
        if len(o) != 1:
            sys.exit(f"big program: outputs differ: {o}")
table(f"Compile time, milliseconds ({N} functions, {lines} lines of Fledge, median of {RUNS})", rows, ["fledge", "rust", "c", "c++"], 1000, chart="compile-time", unit_name=" ms")
shutil.rmtree(TMP, ignore_errors=True)
