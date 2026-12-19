#!/usr/bin/env python3
"""Benchmarks of the modules on C libraries (sqlite, postgres, zip, crypto): bench/modules/NAME/bench.py calls main.

Each folder has, per workload W, W.fdg and the same program in other languages where they have a usual library
for it: W.rs (a Cargo project rust/ with one binary per W.rs), W.c, and for the interpreters W.py, W.php, W.js
(Node), W.lua (Lua 5.4 and LuaJIT) and W.rb. gen.py writes the input into a folder that every program gets as its
argument; it may also start a server (postgres), which stop.py stops. A C file names its libraries in a line
`// pkg: libsodium` (pkg-config) or `// cflags: -lz`. All versions of a workload must print the same.

Two kinds of tables per module (RULES.md): compiled (fledge --release, fledge, rust, c) and interpreters (fledge
interp, fledge run, python, php, node, lua, luajit, ruby), each for time and memory, and the sizes of programs
and sources. With --readme the section `## NAME` of bench/modules/README.md is replaced and its charts drawn.
Usage: bench/modules/NAME/bench.py [runs] [--min] [--readme]
"""
import os, platform, re, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, ".."))
from marks import LEGEND, TOL, mark_row  # noqa: E402
import langs  # noqa: E402  C#, Java, Kotlin, Go, Swift, Zig: built by bench/langs.py
import builds  # noqa: E402
import native  # noqa: E402

FLEDGE = os.path.realpath(os.path.join(HERE, "..", "..", "target", "release", "fledge"))
# "fledge --release no-asm": the same release program with FLEDGE_NO_ASM=1, so without the hand-written vector code
# (src/runtime.c "simd"); only for modules that use it (main(..., asm=True)).
NOASM = "fledge --release no-asm"
COMPILED = ["fledge --release", NOASM, "fledge", "rust", "c", *langs.COLS]
# --min: the best run instead of the median, for a busy machine
STAT, STAT_NAME = (min, "best") if "--min" in sys.argv[1:] else (statistics.median, "median")
INTERP = ["fledge interp", "fledge run", "python", "php", "node", "lua", "luajit", "ruby"]
SOURCE = {"fledge --release": "fdg", NOASM: "fdg", "fledge": "fdg", "fledge interp": "fdg", "fledge run": "fdg", "rust": "rs", "c": "c",
          **{c: langs.EXT[c] for c in langs.COLS}, "python": "py", "php": "php", "node": "js", "lua": "lua", "luajit": "lua", "ruby": "rb"}
TOOL = {"python": [sys.executable, "-I"], "php": ["php"], "node": ["node", "--no-warnings"], "lua": ["lua"],
        "luajit": ["luajit"], "ruby": ["ruby"]}
BREW = ["/opt/homebrew/opt/libpq/lib/pkgconfig", "/opt/homebrew/opt/libzip/lib/pkgconfig", "/opt/homebrew/opt/libsodium/lib/pkgconfig",
        "/opt/homebrew/opt/sqlite/lib/pkgconfig", "/opt/homebrew/opt/zlib/lib/pkgconfig", "/opt/homebrew/lib/pkgconfig"]


def sh(c, **kw):
    r = builds.run(c, capture_output=True, text=True, **kw)
    if r.returncode:
        sys.exit(f"{' '.join(c)}\n{r.stdout}{r.stderr}")
    return r.stdout


def once(cmd):
    """seconds, peak memory in MB and output of one run"""
    native.check(cmd)
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        t = time.perf_counter()
        p = subprocess.Popen(cmd, stdout=out, stderr=err)
        _, status, ru = os.wait4(p.pid, 0)
        s = time.perf_counter() - t
        out.seek(0)
        err.seek(0)
        if os.waitstatus_to_exitcode(status):
            sys.exit(f"{' '.join(cmd)}: exit code {os.waitstatus_to_exitcode(status)}\n{out.read().decode()}{err.read().decode()}")
        kb = ru.ru_maxrss / (1024 if platform.system() == "Darwin" else 1)
        return s, kb / 1024, out.read().decode().strip()


def env_pkg():
    return dict(os.environ, PKG_CONFIG_PATH=":".join([os.environ.get("PKG_CONFIG_PATH", "")] + BREW))


def cflags(path):
    out = []
    for line in open(path):
        if line.startswith("// cflags:"):
            out += line.split(":", 1)[1].split()
        elif line.startswith("// pkg:"):
            out += sh(["pkg-config", "--cflags", "--libs", *line.split(":", 1)[1].split()], env=env_pkg()).split()
    return out


def strip(line, mark):
    """the line without a comment; a mark inside quotes is text"""
    q = None
    for i, c in enumerate(line):
        if q:
            q = None if c == q and line[i - 1] != "\\" else q
        elif c in "\"'`":
            q = c
        elif line.startswith(mark, i):
            return line[:i].rstrip()
    return line.rstrip()


def source(path):
    """lines and o200k tokens of the source without comments and blank lines"""
    text = open(path).read()
    mark = {"py": "#", "rb": "#", "lua": "--"}.get(path.rsplit(".", 1)[1], "//")
    if mark == "//":
        text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = text.replace("<?php", "")
    lines = [l for l in (strip(l, mark) for l in text.split("\n")) if l.strip()]
    body = "\n".join(lines)
    r = subprocess.run(["node", "-e", "process.stdout.write(String(require('gpt-tokenizer/encoding/o200k_base').encode(require('fs').readFileSync(0,'utf8')).length))"],
                       input=body, capture_output=True, text=True, cwd=os.path.join(HERE, "..", ".."))
    return len(lines), int(r.stdout) if r.returncode == 0 else None


def noise(v):
    if len(v) < 2:
        return 0
    q = statistics.quantiles(v, n=4)
    m = statistics.median(v)
    return (q[2] - q[0]) / m if m else 0


def workload(d, tmp, data, rust, w, runs, asm=False, lang_opts=None):
    cmds, size, src = {}, {}, {}
    p = os.path.join(d, w)
    have = langs.available()
    for col in COMPILED + INTERP:
        f = f"{p}.{SOURCE[col]}"
        if not os.path.exists(f) or (col in TOOL and not shutil.which(TOOL[col][0])):
            continue
        if col in langs.COLS:
            if col not in have:
                continue
            try:  # lang_opts: extra arguments of langs.build, such as the C libraries of Zig
                b = langs.build(col, f, os.path.join(tmp, f"{w}-{col.replace(' ', '').replace('#', 'sharp')}"), **(lang_opts or {}))
            except RuntimeError as e:
                print(f"{w}: {col} not built: {str(e)[-500:]}", file=sys.stderr)
                continue
            cmds[col], size[col] = [*b.cmd, data], b.size
        elif col == "fledge --release" or col == "fledge":
            x = os.path.join(tmp, f"{w}-{col.replace(' ', '').replace('-', '')}")
            sh([FLEDGE, "build", *(["--release"] if col == "fledge --release" else []), f, "-o", x])
            cmds[col], size[col] = [x, data], os.path.getsize(x)
        elif col == NOASM:
            if not asm:
                continue
            x = os.path.join(tmp, f"{w}-noasm")
            sh([FLEDGE, "build", "--release", f, "-o", x])
            cmds[col] = ["env", "FLEDGE_NO_ASM=1", x, data]  # env execs the program: the same process is measured
        elif col == "fledge interp":
            cmds[col] = [FLEDGE, "run", "--interpret", f, data]
        elif col == "fledge run":
            cmds[col] = [FLEDGE, "run", f, data]
        elif col == "rust":
            x = os.path.join(rust, "release", w)
            if not os.path.exists(x):
                continue
            cmds[col], size[col] = [x, data], os.path.getsize(x)
        elif col == "c":
            x = os.path.join(tmp, f"{w}-c")
            sh(["clang", "-O3", f, "-o", x, *cflags(f), "-lm"])
            cmds[col], size[col] = [x, data], os.path.getsize(x)
        else:
            cmds[col] = [*TOOL[col], f, data]
        src[col] = source(f)
    for c in cmds.values():  # macOS checks a new program on its first start
        once(c)
    t, mb, out = {}, {}, {}
    for _ in range(runs):  # interleaved, so slow moments hit everyone
        for col, c in cmds.items():
            s, m, o = once(c)
            t.setdefault(col, []).append(s)
            mb.setdefault(col, []).append(m)
            out[col] = o
    if len(set(out.values())) > 1:
        sys.exit(f"{w}: outputs differ: {out}")
    print(f"{w}: " + ", ".join(f"{k} {STAT(v):.3f} s" for k, v in t.items()), file=sys.stderr, flush=True)
    return {"w": w, "t": {k: STAT(v) for k, v in t.items()}, "mb": {k: STAT(v) for k, v in mb.items()},
            "size": size, "src": src, "tol": max([TOL] + [noise(v) for v in t.values()])}


def tables(module, rows, runs, notes):
    cap = f"{machine()}, {time.strftime('%Y-%m-%d')}, load {os.getloadavg()[0]:.0f}; {STAT_NAME} of {runs} runs"
    out = [f"## {module}\n", notes + "\n" if notes else "", f"{LEGEND}\n"]

    def one(name, title, unit, cols, get, fmt, tol=lambda r: TOL, label=lambda c: c):
        cols = [c for c in cols if any(get(r, c) is not None for r in rows)]
        if len(cols) < 1:
            return
        out.append(f"### {title}\n")
        out.append(f'<!-- chart: {module}-{name} unit="{unit}" title="{module}: {title}" caption="{cap}" -->')
        out.append("| | " + " | ".join(map(label, cols)) + " |")
        out.append("|---|" + "---:|" * len(cols))
        for r in rows:
            cells = [fmt(get(r, c)) if get(r, c) is not None else "–" for c in cols]
            out.append(f"| {r['w']} | " + " | ".join(mark_row(cells, tol=tol(r))) + " |")
        out.append("")

    g3 = lambda v: f"{v:.3g}"
    one("time", "Compiled: run time, seconds", " s", COMPILED, lambda r, c: r["t"].get(c), g3, lambda r: r["tol"])
    one("interp-time", "Interpreters: run time, seconds", " s", INTERP, lambda r, c: r["t"].get(c), g3, lambda r: r["tol"])
    one("memory", "Compiled: peak memory, MB", " MB", COMPILED, lambda r, c: r["mb"].get(c), g3)
    one("interp-memory", "Interpreters: peak memory, MB", " MB", INTERP, lambda r, c: r["mb"].get(c), g3)
    one("size", "Compiled: size of the program, KB", " KB", COMPILED, lambda r, c: r["size"][c] / 1024 if c in r["size"] else None, lambda v: f"{v:.0f}")
    # C# and C# AOT share one source
    names = ["fledge --release", "rust", "c", *[c for c in langs.COLS if c != "C# AOT"], "python", "php", "node", "lua", "ruby"]
    name = lambda c: "fledge" if c == "fledge --release" else c
    tok = lambda r, c: r["src"][c][1] if c in r["src"] else None
    lin = lambda r, c: r["src"][c][0] if c in r["src"] else None
    ncomp = 3 + len(langs.COLS) - 1
    for kind, cols in (("Compiled", names[:ncomp]), ("Interpreters", ["fledge --release"] + names[ncomp:])):
        k = "compiled" if kind == "Compiled" else "interp"
        one(f"{k}-tokens", f"{kind}: source tokens", "", cols, tok, str, label=name)
        one(f"{k}-lines", f"{kind}: source lines", "", cols, lin, str, label=name)
    return "\n".join(out)


def machine():
    if platform.system() == "Darwin":
        cpu = subprocess.run(["sysctl", "-n", "machdep.cpu.brand_string"], capture_output=True, text=True).stdout.strip()
        return f"{cpu}, macOS {platform.mac_ver()[0]}"
    return f"{platform.machine()} {platform.system()}"


def main(folder, module, notes="", asm=False, lang_opts=None):
    args = sys.argv[1:]
    runs = int(next((a for a in args if a.isdigit()), 5))
    tmp = tempfile.mkdtemp()
    data = os.path.join(tmp, "data")
    os.makedirs(data)
    rust = os.path.join(tmp, "rust")
    print(f"{module}: {machine()}, load {os.getloadavg()[0]:.1f}", file=sys.stderr)
    if os.path.exists(os.path.join(folder, "gen.py")):
        sh([sys.executable, os.path.join(folder, "gen.py"), data])
    rows = []
    try:
        if shutil.which("cargo") and os.path.exists(os.path.join(folder, "rust", "Cargo.toml")):
            sh(["cargo", "build", "--release", "-q", "--target-dir", rust], cwd=os.path.join(folder, "rust"), env=env_pkg())
        for w in sorted({f[:-4] for f in os.listdir(folder) if f.endswith(".fdg")}):
            rows.append(workload(folder, tmp, data, rust, w, runs, asm, lang_opts))
    finally:
        if os.path.exists(os.path.join(folder, "stop.py")):
            subprocess.run([sys.executable, os.path.join(folder, "stop.py"), data])
    text = tables(module, rows, runs, notes)
    print(text)
    if "--readme" in args:
        path = os.path.join(HERE, "README.md")
        old = open(path).read()
        part = re.compile(rf"^## {re.escape(module)}\n.*?(?=^## |\Z)", re.S | re.M)
        new = part.sub(lambda m: text + "\n", old) if part.search(old) else old.rstrip("\n") + "\n\n" + text + "\n"
        open(path, "w").write(new)
        subprocess.run([sys.executable, os.path.join(HERE, "..", "charts.py"), path], check=True)
    shutil.rmtree(tmp, ignore_errors=True)
