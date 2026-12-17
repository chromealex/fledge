"""For module benchmarks made of workloads: per workload W, the files W.fdg, W.rs (a binary of the Cargo project
rust/), W.c and W.py, each optional except W.fdg. gen.py, if there, writes the input files into a folder;
every program gets that folder as its only argument. A bench.py calls run(module, about) and gets the tables.
"""
import os, shutil, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import FLEDGE, RUNS, sh, measure, table, lines, machine  # noqa: E402

COLS = ["fledge --release", "fledge", "rust", "c", "python"]
SRC = {"fledge": "fdg", "rust": "rs", "c": "c", "python": "py"}


def o200k(path):
    """o200k tokens of the source without comment lines and blank lines (needs `npm install gpt-tokenizer`)"""
    mark = "#" if path.endswith(".py") else "//"
    text = "\n".join(l.rstrip() for l in open(path) if l.strip() and not l.strip().startswith(mark))
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
    js = "process.stdout.write(String(require('gpt-tokenizer/encoding/o200k_base').encode(require('fs').readFileSync(0,'utf8')).length))"
    try:
        r = subprocess.run(["node", "-e", js], input=text, capture_output=True, text=True, cwd=root)
        return int(r.stdout) if r.returncode == 0 else None
    except (OSError, ValueError):
        return None


def run(module, about, workloads, names=None, runs=RUNS, python=None):
    """workloads: in order; names: workload -> row name. Prints the section of bench/modules/README.md."""
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), module)
    tmp = tempfile.mkdtemp()
    data = os.path.join(tmp, "data")
    os.makedirs(data)
    if os.path.exists(os.path.join(here, "gen.py")):
        sh([sys.executable, os.path.join(here, "gen.py"), data])
    rust = os.path.join(tmp, "rust")
    if os.path.exists(os.path.join(here, "rust", "Cargo.toml")):
        sh(["cargo", "build", "--release", "-q", "--target-dir", rust], cwd=os.path.join(here, "rust"))
    times, memory, sizes, srcs = [], [], [], []
    for w in workloads:
        exe, cmds = {}, {}
        f = os.path.join(here, w + ".fdg")
        for v, flag in [("fledge --release", ["--release"]), ("fledge", [])]:
            exe[v] = os.path.join(tmp, w + v.replace(" ", "").replace("-", ""))
            sh([FLEDGE, "build", *flag, f, "-o", exe[v]])
        if os.path.exists(os.path.join(rust, "release", w)) and os.path.exists(os.path.join(here, w + ".rs")):
            exe["rust"] = os.path.join(rust, "release", w)
        if os.path.exists(os.path.join(here, w + ".c")):
            exe["c"] = os.path.join(tmp, w + "-c")
            sh(["cc", "-O3", os.path.join(here, w + ".c"), "-o", exe["c"], "-lm"])
        cmds = {v: [x, data] for v, x in exe.items()}
        if os.path.exists(os.path.join(here, w + ".py")):
            cmds["python"] = [python or sys.executable, "-I", os.path.join(here, w + ".py"), data]
        t, mb = measure(cmds, runs)
        row = names.get(w, w) if names else w
        times.append((row, t))
        memory.append((row, mb))
        sizes.append((row, {v: os.path.getsize(x) / 1024 for v, x in exe.items()}))
        src = {}
        for v, ext in SRC.items():
            p = os.path.join(here, f"{w}.{ext}")
            if os.path.exists(p):
                src[v] = o200k(p) or lines(p)
        srcs.append((row, src))
        print(f"{module}/{w}: " + ", ".join(f"{v} {s:.3f} s" for v, s in t.items()), file=sys.stderr, flush=True)
    print(f"\n## {module}\n\n{about}\n\n{machine()}; median of {runs} runs.")
    have = lambda rows, cols: [c for c in cols if any(c in r[1] for r in rows)]
    table(f"{module}: run time, seconds", times, have(times, COLS), chart=f"{module}-run-time", unit=" s")
    table(f"{module}: peak memory, MB", memory, have(memory, COLS), "{:.1f}", chart=f"{module}-memory", unit=" MB")
    table(f"{module}: size of the program, KB", sizes, have(sizes, COLS), "{:.0f}", chart=f"{module}-size", unit=" KB")
    table(f"{module}: size of the source, tokens (o200k)", srcs, have(srcs, list(SRC)), "{:.0f}", chart=f"{module}-source")
    shutil.rmtree(tmp, ignore_errors=True)
