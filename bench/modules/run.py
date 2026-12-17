#!/usr/bin/env python3
"""Benchmarks of the standard modules: the same workloads in Fledge, Rust (with well-known crates), C and Python.

Usage: bench/run.py --modules [name ...] [--runs N]      (or this file directly)
Each folder bench/modules/<module>/ has, per workload W, W.fdg, W.rs, W.c and W.py (C and Python where natural;
a C file that starts with `// pkg-config: lib` is built with that library, and skipped without it),
a Cargo project rust/ whose binaries are the W.rs files, and optionally gen.py, which writes the input files
into a folder; every program gets that folder as its argument. All versions of a workload must print the same.
Prints a Markdown table per module: run time, peak memory, size of the built program, and size of the source
in lines and tokens (tokens need `npm install --no-save gpt-tokenizer`).
"""
import os, platform, re, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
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


def c_flags(path):
    """flags for a C file whose first line is `// pkg-config: lib`; None when that library is missing"""
    first = open(path).readline()
    if not first.startswith("// pkg-config:"):
        return []
    env = dict(os.environ)
    if os.path.isdir("/opt/homebrew/lib/pkgconfig"):  # Homebrew on arm64, before an older one in /usr/local
        env["PKG_CONFIG_PATH"] = "/opt/homebrew/lib/pkgconfig" + os.pathsep + env.get("PKG_CONFIG_PATH", "")
    r = subprocess.run(["pkg-config", "--cflags", "--libs", first.split(":", 1)[1].strip()], capture_output=True, text=True, env=env)
    if r.returncode:
        print(f"{path}: skipped, pkg-config found no {first.split(':', 1)[1].strip()}", file=sys.stderr)
        return None
    return r.stdout.split()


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
                flags = c_flags(p)
                if flags is None:
                    continue
                sh(["clang", "-O3", p, "-o", x, *flags, "-lm"])
            elif lang == "rust":
                x = os.path.join(d, "rust", "target", "release", w)
                if not os.path.exists(x):
                    continue
            if lang == "python":
                exe[lang] = [sys.executable, "-I", p, data]
            else:
                exe[lang] = [x, data]
                size[lang] = os.path.getsize(x)
        for _ in range(runs):  # interleaved, so slow moments hit everyone
            for lang, cmd in exe.items():
                s, m, o = run(cmd)
                t.setdefault(lang, []).append(s)
                kb.setdefault(lang, []).append(m)
                out[lang] = o
        if len(set(out.values())) != 1:
            sys.exit(f"{module}/{w}: outputs differ: {out}")
        rows.append((w, {k: statistics.median(v) for k, v in t.items()}, {k: statistics.median(v) for k, v in kb.items()}, size, src))
        print(f"{module}/{w}: " + ", ".join(f"{k} {statistics.median(v):.3f} s" for k, v in t.items()), file=sys.stderr, flush=True)
    return rows


def table(module, rows, runs):
    langs = [l for l in LANGS if any(l in r[1] for r in rows)]
    cell = lambda v, f: f(v) if v is not None else "–"
    print(f"\n### {module}\n\nRun time in seconds (median of {runs}), peak memory in MB, program size in KB, source lines / tokens.\n")
    print("| workload | " + " | ".join(f"{l} s" for l in langs) + " | " + " | ".join(f"{l} MB" for l in langs) + " |")
    print("|---|" + "---:|" * (2 * len(langs)))
    for w, t, kb, size, src in rows:
        print(f"| {w} | " + " | ".join(cell(t.get(l), lambda v: f"{v:.3g}") for l in langs) + " | "
              + " | ".join(cell(kb.get(l), lambda v: f"{v / 1024:.3g}") for l in langs) + " |")
    print("\n| workload | " + " | ".join(f"{l} KB" for l in langs if l != "python") + " | " + " | ".join(f"{l} lines/tokens" for l in langs) + " |")
    print("|---|" + "---:|" * (2 * len(langs) - 1))
    for w, t, kb, size, src in rows:
        print(f"| {w} | " + " | ".join(cell(size.get(l), lambda v: f"{v / 1024:.0f}") for l in langs if l != "python") + " | "
              + " | ".join(cell(src.get(l), lambda v: f"{v[0]} / {v[1] if v[1] is not None else '?'}") for l in langs) + " |")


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
