"""Benchmarks of a module whose folder has, per workload W, W.fdg, W.rs and W.c (C where natural), and versions that
run from source: W.py, W.php, W.js (Node.js and Bun), W.rb, W.lua (Lua 5.4 and LuaJIT), where the language has a
usual library for the task. Compiled versions and those run from source get separate tables ("interpreters").

A bench.py calls run(folder, title). gen.py in the folder (if any) writes the input files into a temporary folder,
which every program gets as its argument. rust/Cargo.toml has one binary per W.rs. A C file whose first line is
`// pkg-config: lib` is built with that library, and left out without it. All versions of a workload must print
the same. Prints Markdown tables, each with a <!-- chart: ... --> line for bench/marks.py and bench/charts.py.
"""
import os, platform, shutil, subprocess, sys, tempfile
from common import FLEDGE, RUNS, INTERP, sh, measure, lines, tokens, machine, interpreters

COLS = ["fledge --release", "fledge", "rust", "c"]
SRC = {".fdg": "fledge", ".rs": "rust", ".c": "c", ".py": "python", ".php": "php", ".js": "js", ".rb": "ruby", ".lua": "lua"}


def c_flags(path):
    """flags for a C file whose first line is `// pkg-config: lib`; None when that library is missing"""
    first = open(path).readline()
    if not first.startswith("// pkg-config:"):
        return []
    lib = first.split(":", 1)[1].strip()
    env = dict(os.environ)
    if os.path.isdir("/opt/homebrew/lib/pkgconfig"):  # Homebrew on arm64, before an older one in /usr/local
        env["PKG_CONFIG_PATH"] = "/opt/homebrew/lib/pkgconfig" + os.pathsep + env.get("PKG_CONFIG_PATH", "")
    r = subprocess.run(["pkg-config", "--cflags", "--libs", lib], capture_output=True, text=True, env=env)
    if r.returncode:
        print(f"{path}: left out, pkg-config finds no {lib}", file=sys.stderr)
        return None
    return r.stdout.split()


def table(name, title, unit, rows, caption, fmt="{:.3g}", cols=COLS):
    cols = [c for c in cols if any(c in v for _, v in rows)]
    print(f'\n<!-- chart: {name} unit="{unit}" title="{title}" caption="{caption}" -->')
    print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for w, v in rows:
        print(f"| {w} | " + " | ".join(fmt.format(v[c]) if c in v else "–" for c in cols) + " |")


def run(folder, module, notes=""):
    tmp = tempfile.mkdtemp()
    data = os.path.join(tmp, "data")
    os.makedirs(data)
    if os.path.exists(os.path.join(folder, "gen.py")):
        sh([sys.executable, os.path.join(folder, "gen.py"), data])
    rust = os.path.join(tmp, "rust")
    if shutil.which("cargo") and os.path.exists(os.path.join(folder, "rust", "Cargo.toml")):
        sh(["cargo", "build", "--release", "-q", "--target-dir", rust], cwd=os.path.join(folder, "rust"))
    work = sorted({f.rsplit(".", 1)[0] for f in os.listdir(folder) if f.endswith(tuple(SRC)) and f != "gen.py"} - {"bench"})
    times, mems, sizes, srcs = [], [], [], []
    for w in work:
        exe, src = {}, {}
        p = os.path.join(folder, w)
        if os.path.exists(p + ".fdg"):
            for mode, col in (["--release"], "fledge --release"), ([], "fledge"):
                exe[col] = os.path.join(tmp, f"{w}-{col.replace(' ', '')}")
                sh([FLEDGE, "build", *mode, p + ".fdg", "-o", exe[col]])
            src["fledge --release"] = p + ".fdg"
        if os.path.exists(os.path.join(rust, "release", w)) and os.path.exists(p + ".rs"):
            exe["rust"] = os.path.join(rust, "release", w)
            src["rust"] = p + ".rs"
        if os.path.exists(p + ".c") and (flags := c_flags(p + ".c")) is not None:
            exe["c"] = os.path.join(tmp, w + "-c")
            sh(["clang", "-O3", p + ".c", "-o", exe["c"], *flags, "-lm"])
            src["c"] = p + ".c"
        cmds = {v: [x, data] for v, x in exe.items()}
        cmds.update(interpreters(p, data))
        for v, c in cmds.items():  # one run each first: macOS checks a new program on its first start
            subprocess.run(c, capture_output=True)
        t, mb = measure(cmds)
        times.append((w, t))
        mems.append((w, mb))
        sizes.append((w, {v: os.path.getsize(x) / 1024 for v, x in exe.items()}))
        srcs.append((w, {SRC[e]: f"{lines(p + e)} / {tokens(p + e)}" for e in SRC if os.path.exists(p + e)}))
        print(f"{module}/{w}: " + ", ".join(f"{v} {s:.3f} s" for v, s in t.items()), file=sys.stderr, flush=True)
    cap = f"{machine()}; median of {RUNS} runs"
    print(f"\n## {module}\n\n{cap}.{(' ' + notes) if notes else ''}\n\n### Run time, seconds")
    table(f"{module}-time", f"{module}: run time", " s", times, cap)
    print("\n### Peak memory, MB")
    table(f"{module}-memory", f"{module}: peak memory", " MB", mems, cap, "{:.1f}")
    print("\n### Size of the program, KB")
    table(f"{module}-size", f"{module}: program size", " KB", sizes, cap, "{:.0f}")
    print("\n### Interpreters: run time from source, seconds (Fledge run, the JIT, for reference)")
    table(f"{module}-interp-time", f"{module}: run time from source", " s", times, cap, cols=INTERP)
    print("\n### Interpreters: peak memory, MB")
    table(f"{module}-interp-memory", f"{module}: peak memory, from source", " MB", mems, cap, "{:.1f}", cols=INTERP)
    for title, langs in ("", ["fledge", "rust", "c"]), (", run from source", ["fledge", "python", "php", "js", "ruby", "lua"]):
        print(f"\n### Size of the source{title}: lines / tokens\n")
        cols = [c for c in langs if any(c in v for _, v in srcs)]
        print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
        for w, v in srcs:
            print(f"| {w} | " + " | ".join(v.get(c, "–") for c in cols) + " |")
    shutil.rmtree(tmp, ignore_errors=True)
