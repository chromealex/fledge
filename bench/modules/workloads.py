#!/usr/bin/env python3
"""Benchmarks of the standard modules: the same workloads in Fledge, compiled languages and interpreters.

Used by bench/modules/NAME/bench.py: bench/run.py --modules NAME [runs].
Each folder bench/modules/<module>/ has, per workload W, W.fdg and where natural W.rs (binaries of the Cargo
project rust/), W.c, W.cpp, and for the interpreters W.py, W.php, W.js (Node and Bun; W.bun.js for Bun alone),
W.lua (Lua and LuaJIT; W.jit.lua for LuaJIT alone) and W.rb, each with its usual library for the task.
Optionally gen.py writes the input files into a folder; every program gets that folder as its argument.
All versions of a workload must print the same. Two kinds of tables, each with a chart (RULES.md):
compiled (Fledge --release, Fledge `build`, Rust, C, C++) and interpreters (Fledge --interpret, Fledge run as
the reference, Python, PHP, Node, Bun, Lua, LuaJIT, Ruby): run time, peak memory, size of the built program
(compiled only), and tokens of the source (need `npm install --no-save gpt-tokenizer`).
"""
import os, platform, re, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from marks import LEGEND, TOL, mark_row  # 🟢 best and 🔴 worst of each row; charts: bench/charts.py README.md
FLEDGE = os.path.join(HERE, "..", "..", "target", "release", "fledge")
TMP = tempfile.mkdtemp()
COMPILED = ["fledge --release", "fledge", "rust", "c", "c++"]
INTERP = ["fledge --interpret", "fledge run", "python", "php", "node", "bun", "lua", "luajit", "ruby"]
# source files whose tokens are counted, per table
SRC = {"compiled": {"fledge": "fdg", "rust": "rs", "c": "c", "c++": "cpp"},
       "interp": {"fledge": "fdg", "python": "py", "php": "php", "js": "js", "lua": "lua", "ruby": "rb"}}


def python():
    """the newest Python 3 on PATH (3.11 and later have tomllib)"""
    for v in range(20, 10, -1):
        p = shutil.which(f"python3.{v}")
        if p:
            return p
    return sys.executable


def interpreters(d, w, data):
    """interpreter name -> command for workload w in folder d, for those installed"""
    f = lambda ext: os.path.join(d, f"{w}.{ext}")
    have = lambda ext: os.path.exists(f(ext))
    cmds = {"fledge --interpret": [FLEDGE, "run", "--interpret", f("fdg"), data], "fledge run": [FLEDGE, "run", f("fdg"), data]}
    if have("py"):
        cmds["python"] = [python(), "-I", f("py"), data]
    if have("php") and shutil.which("php"):
        cmds["php"] = ["php", "-d", "memory_limit=-1", f("php"), data]
    if have("js") and shutil.which("node"):
        cmds["node"] = ["node", f("js"), data]
    js = f("bun.js") if have("bun.js") else f("js") if have("js") else None
    if js and shutil.which("bun"):
        cmds["bun"] = ["bun", js, data]
    if have("lua") and shutil.which("lua"):
        cmds["lua"] = ["lua", f("lua"), data]
    jit = f("jit.lua") if have("jit.lua") else f("lua") if have("lua") else None
    if jit and shutil.which("luajit"):
        cmds["luajit"] = ["luajit", jit, data]
    if have("rb") and shutil.which("ruby"):
        cmds["ruby"] = ["ruby", f("rb"), data]
    return cmds


def sh(c, **kw):
    r = subprocess.run(c, capture_output=True, text=True, **kw)
    if r.returncode:
        sys.exit(f"{' '.join(c)}\n{r.stdout}{r.stderr}")
    return r.stdout


LAUNCH = os.path.join(TMP, "launch")
open(LAUNCH + ".c", "w").write(r"""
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
    if (p == 0) { execvp(argv[2], argv + 2); _exit(127); }
    wait4(p, &status, 0, &r);
    clock_gettime(CLOCK_MONOTONIC, &b);
    FILE *f = fopen(argv[1], "w");
#ifdef __APPLE__
    r.ru_maxrss /= 1024;
#endif
    fprintf(f, "%.6f %ld\n", (b.tv_sec - a.tv_sec) + (b.tv_nsec - a.tv_nsec) * 1e-9, r.ru_maxrss);
    fclose(f);
    return WIFEXITED(status) ? WEXITSTATUS(status) : 1;
}""")
sh(["cc", "-O2", LAUNCH + ".c", "-o", LAUNCH])


def run(cmd):
    r = subprocess.run([LAUNCH, LAUNCH + ".out", *cmd], capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{' '.join(cmd)}: exit code {r.returncode}\n{r.stderr}")
    t, kb = open(LAUNCH + ".out").read().split()
    return float(t), int(kb), r.stdout.strip()


def strip(line, mark):
    """the line without a comment; a mark inside quotes is text"""
    q = None
    for i, c in enumerate(line):
        if q:
            q = None if c == q and line[i - 1] != "\\" else q
        elif c in "\"'" and mark != "//" or c == '"':
            q = c
        elif line.startswith(mark, i):
            return line[:i].rstrip()
    return line.rstrip()


def tokens(path):
    """lines and o200k tokens of the source without comments, docstrings and blank lines"""
    text = open(path).read()
    mark = "#" if path.endswith((".py", ".rb")) else "--" if path.endswith(".lua") else "//"
    text = re.sub(r"/\*.*?\*/" if mark == "//" else r'""".*?"""' if mark == "#" else r"--\[\[.*?\]\]", "", text, flags=re.S)
    lines = [l for l in (strip(l, mark) for l in text.split("\n")) if l.strip()]
    body = "\n".join(lines)
    try:
        r = subprocess.run(["node", "-e", "process.stdout.write(String(require('gpt-tokenizer/encoding/o200k_base').encode(require('fs').readFileSync(0,'utf8')).length))"],
                           input=body, capture_output=True, text=True, cwd=os.path.join(HERE, "..", ".."))
        tok = int(r.stdout) if r.returncode == 0 else None
    except (OSError, ValueError):
        tok = None
    return len(lines), tok


def workloads(d):
    return sorted({f[:-4] for f in os.listdir(d) if f.endswith(".fdg")})


def measure(cmds, runs):
    """medians of time and memory per version, and the spread of the times; all must print the same"""
    out, t, kb = {}, {}, {}
    for cmd in cmds.values():  # macOS checks a new program on its first start, which takes up to a second
        run(cmd)
    for _ in range(runs):  # interleaved, so slow moments hit everyone
        for v, cmd in cmds.items():
            s, m, o = run(cmd)
            t.setdefault(v, []).append(s)
            kb.setdefault(v, []).append(m)
            out[v] = o
    if len(set(out.values())) > 1:
        sys.exit(f"outputs differ: {out}")
    spread = max([TOL] + [noise(v) for v in t.values()])
    return {k: statistics.median(v) for k, v in t.items()}, {k: statistics.median(v) for k, v in kb.items()}, spread


def bench(module, runs, interp=True):
    d = os.path.join(HERE, module)
    data = os.path.join(TMP, module + "-data")
    os.makedirs(data, exist_ok=True)
    if os.path.exists(os.path.join(d, "gen.py")):
        sh([sys.executable, os.path.join(d, "gen.py"), data])
    if shutil.which("cargo") and os.path.exists(os.path.join(d, "rust", "Cargo.toml")):
        sh(["cargo", "build", "--release", "-q", "--manifest-path", os.path.join(d, "rust", "Cargo.toml")])
    rows = {"compiled": [], "interp": []}
    for w in workloads(d):
        p = lambda ext: os.path.join(d, f"{w}.{ext}")
        exe = {}
        for v, flag in [("fledge --release", ["--release"]), ("fledge", [])]:
            exe[v] = os.path.join(TMP, f"{module}-{w}-fledge{flag[0][2:] if flag else ''}")
            sh([FLEDGE, "build", *flag, p("fdg"), "-o", exe[v]])
        if os.path.exists(os.path.join(d, "rust", "target", "release", w)) and os.path.exists(p("rs")):
            exe["rust"] = os.path.join(d, "rust", "target", "release", w)
        if os.path.exists(p("c")):
            exe["c"] = os.path.join(TMP, f"{module}-{w}-c")
            sh(["clang", "-O3", p("c"), "-o", exe["c"], "-lm"])
        if os.path.exists(p("cpp")):
            exe["c++"] = os.path.join(TMP, f"{module}-{w}-cpp")
            sh(["clang++", "-O3", "-std=c++20", p("cpp"), "-o", exe["c++"]])
        size = {v: os.path.getsize(x) for v, x in exe.items()}
        kinds = [("compiled", {v: [x, data] for v, x in exe.items()})]
        if interp:
            kinds.append(("interp", interpreters(d, w, data)))
        for kind, cmds in kinds:
            t, kb, spread = measure(cmds, runs)
            src = {}
            for lang, ext in SRC[kind].items():
                if os.path.exists(p(ext)):
                    src[lang] = tokens(p(ext))
            rows[kind].append((w, t, kb, size if kind == "compiled" else {}, src, spread))
            print(f"{module}/{w}: " + ", ".join(f"{k} {v:.3f} s" for k, v in t.items()), file=sys.stderr, flush=True)
    return rows


def noise(runs):
    """spread between the quartiles of repeated runs, relative to their median"""
    if len(runs) < 2:
        return 0
    q = statistics.quantiles(runs, n=4)
    return (q[2] - q[0]) / statistics.median(runs)


def table(module, rows, runs):
    """per kind of table (compiled, interpreters): time, memory, size (compiled only) and tokens, each with a
    chart line for bench/charts.py"""
    cap = f"{platform.machine()} {platform.system()}, {time.strftime('%Y-%m-%d')}"
    print(f"\n### {module}\n\n{LEGEND} Run time is the median of {runs} runs.")
    for kind, cols, name in [("compiled", COMPILED, "compiled"), ("interp", INTERP, "interpreters")]:
        rs = rows[kind]
        if not rs:
            continue
        have = lambda keys, i: [c for c in keys if any(c in r[i] for r in rs)]
        tag = "" if kind == "compiled" else "-interp"
        parts = [
            ("time", "Run time", " s", have(cols, 1), 1, lambda v: f"{v:.3g}", lambda r: r[5]),
            ("memory", "Peak memory", " MB", have(cols, 2), 2, lambda v: f"{v / 1024:.3g}", lambda r: TOL),
            ("size", "Size of the program", " KB", have(cols, 3), 3, lambda v: f"{v / 1024:.0f}", lambda r: TOL),
            ("tokens", "Source tokens", "", have(list(SRC[kind]), 4), 4, lambda v: f"{v[1]}" if v[1] else "–", lambda r: 0),
        ]
        print(f"\n#### {module}: {name}")
        for key, title, unit, keys, i, fmt, tol in parts:
            if not keys:
                continue
            print(f'\n<!-- chart: modules-{module}{tag}-{key} unit="{unit}" title="{module}, {name}: {title.lower()}{"," + unit if unit else ""}" caption="{cap}" -->')
            print(f"| {title} | " + " | ".join(keys) + " |\n|---|" + "---:|" * len(keys))
            for r in rs:
                cells = [fmt(r[i][c]) if c in r[i] else "–" for c in keys]
                print(f"| {r[0]} | " + " | ".join(mark_row(cells, tol=tol(r))) + " |")


def main(argv):
    runs = int(next((a for a in argv if a.isdigit()), 5))
    names = [a for a in argv if not a.isdigit()]
    load = os.getloadavg()[0]
    print(f"{platform.platform()}, {platform.machine()}, {os.cpu_count()} cores, {time.strftime('%Y-%m-%d')}, load {load:.1f}", file=sys.stderr)
    for n in names:
        table(n, bench(n, runs), runs)


if __name__ == "__main__":
    main(sys.argv[1:])
