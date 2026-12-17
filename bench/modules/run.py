#!/usr/bin/env python3
"""Benchmarks of the standard modules: the same workloads in Fledge, Rust (with well-known crates), C and Python.

Usage: bench/run.py --modules [name ...] [--runs N]      (or this file directly)
Each folder bench/modules/<module>/ has, per workload W, W.fdg, W.rs, W.c and W.py (C and Python where natural),
a Cargo project rust/ whose binaries are the W.rs files, and optionally gen.py, which writes the input files
into a folder; every program gets that folder as its argument. All versions of a workload must print the same.
Prints a Markdown table per module: run time, peak memory, size of the built program, and size of the source
in lines and tokens (tokens need `npm install --no-save gpt-tokenizer`).
"""
import os, platform, re, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from marks import LEGEND, TOL, mark_row  # 🟢 best and 🔴 worst of each row; charts: bench/charts.py README.md
FLEDGE = os.path.join(HERE, "..", "..", "target", "release", "fledge")
TMP = tempfile.mkdtemp()
LANGS = ["fledge", "rust", "c", "python"]
EXT = {"fledge": "fdg", "rust": "rs", "c": "c", "python": "py"}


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
        elif c in "\"'" and mark == "#" or c == '"':
            q = c
        elif line.startswith(mark, i):
            return line[:i].rstrip()
    return line.rstrip()


def tokens(path):
    """lines and o200k tokens of the source without comments, docstrings and blank lines"""
    text = open(path).read()
    mark = "#" if path.endswith(".py") else "//"
    text = re.sub(r"/\*.*?\*/" if mark == "//" else r'""".*?"""', "", text, flags=re.S)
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


def bench(module, runs):
    d = os.path.join(HERE, module)
    data = os.path.join(TMP, module + "-data")
    os.makedirs(data, exist_ok=True)
    if os.path.exists(os.path.join(d, "gen.py")):
        sh([sys.executable, os.path.join(d, "gen.py"), data])
    if shutil.which("cargo") and os.path.exists(os.path.join(d, "rust", "Cargo.toml")):
        sh(["cargo", "build", "--release", "-q", "--manifest-path", os.path.join(d, "rust", "Cargo.toml")])
    rows = []
    for w in workloads(d):
        exe, out, t, kb, size, src = {}, {}, {}, {}, {}, {}
        for lang in LANGS:
            p = os.path.join(d, f"{w}.{EXT[lang]}")
            if not os.path.exists(p):
                continue
            src[lang] = tokens(p)
            x = os.path.join(TMP, f"{module}-{w}-{lang}")
            if lang == "fledge":
                sh([FLEDGE, "build", "--release", p, "-o", x])
            elif lang == "c":
                sh(["clang", "-O3", p, "-o", x, "-lm"])
            elif lang == "rust":
                x = os.path.join(d, "rust", "target", "release", w)
                if not os.path.exists(x):
                    continue
            if lang == "python":
                exe[lang] = [sys.executable, "-I", p, data]
            else:
                exe[lang] = [x, data]
                size[lang] = os.path.getsize(x)
        for cmd in exe.values():  # macOS checks a new program on its first start, which takes up to a second
            run(cmd)
        for _ in range(runs):  # interleaved, so slow moments hit everyone
            for lang, cmd in exe.items():
                s, m, o = run(cmd)
                t.setdefault(lang, []).append(s)
                kb.setdefault(lang, []).append(m)
                out[lang] = o
        if len(set(out.values())) != 1:
            sys.exit(f"{module}/{w}: outputs differ: {out}")
        spread = max([TOL] + [noise(v) for v in t.values()])
        rows.append((w, {k: statistics.median(v) for k, v in t.items()}, {k: statistics.median(v) for k, v in kb.items()}, size, src, spread))
        print(f"{module}/{w}: " + ", ".join(f"{k} {statistics.median(v):.3f} s" for k, v in t.items()), file=sys.stderr, flush=True)
    return rows


def noise(runs):
    """spread between the quartiles of repeated runs, relative to their median"""
    if len(runs) < 2:
        return 0
    q = statistics.quantiles(runs, n=4)
    return (q[2] - q[0]) / statistics.median(runs)


def table(module, rows, runs):
    """four tables per module, each with a chart line for bench/charts.py: time, memory, size, tokens"""
    langs = [l for l in LANGS if any(l in r[1] for r in rows)]
    built = [l for l in langs if l != "python"]
    cap = f"{platform.machine()} {platform.system()}, {time.strftime('%Y-%m-%d')}"
    parts = [
        ("time", "Run time", " s", langs, lambda r, l: r[1].get(l), lambda v: f"{v:.3g}", lambda r: r[5]),
        ("memory", "Peak memory", " MB", langs, lambda r, l: r[2].get(l), lambda v: f"{v / 1024:.3g}", lambda r: TOL),
        ("size", "Size of the program", " KB", built, lambda r, l: r[3].get(l), lambda v: f"{v / 1024:.0f}", lambda r: TOL),
        ("tokens", "Source tokens", "", langs, lambda r, l: (r[4].get(l) or (None, None))[1], lambda v: f"{v}", lambda r: 0),
    ]
    print(f"\n### {module}\n\n{LEGEND} Run time is the median of {runs} runs.")
    for key, title, unit, cols, get, fmt, tol in parts:
        print(f'\n<!-- chart: modules-{module}-{key} unit="{unit}" title="{module}: {title.lower()}{"," + unit if unit else ""}" caption="{cap}" -->')
        print(f"| {title} | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
        for r in rows:
            cells = [fmt(get(r, l)) if get(r, l) is not None else "–" for l in cols]
            print(f"| {r[0]} | " + " | ".join(mark_row(cells, tol=tol(r))) + " |")


def main(argv):
    runs = 5
    if "--runs" in argv:
        i = argv.index("--runs")
        runs = int(argv[i + 1])
        argv = argv[:i] + argv[i + 2:]
    names = [a for a in argv if not a.startswith("-")] or sorted(
        n for n in os.listdir(HERE) if os.path.isdir(os.path.join(HERE, n)) and workloads(os.path.join(HERE, n)))
    load = os.getloadavg()[0]
    print(f"{platform.platform()}, {platform.machine()}, {os.cpu_count()} cores, {time.strftime('%Y-%m-%d')}, load {load:.1f}", file=sys.stderr)
    for n in names:
        table(n, bench(n, runs), runs)


if __name__ == "__main__":
    main([a for a in sys.argv[1:] if a != "--modules"])
