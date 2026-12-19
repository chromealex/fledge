"""Benchmarks of a module whose folder has, per workload W, W.fdg and versions in other languages.

Compiled: W.rs (rust/Cargo.toml has one binary per W.rs), W.c, W.cpp (clang++ -O3). Interpreted: W.py, W.php, W.js (Node and Bun),
W.lua (Lua and LuaJIT), W.rb, and the Fledge source through `fledge run --interpret` and `fledge run` (JIT).
A bench.py calls run(folder, title). gen.py in the folder (if any) writes the input files into a temporary folder,
which every program gets as its argument. A C file whose first line is `// pkg-config: lib` is built with that
library, and left out without it. All versions of a workload must print the same; one that fails or prints
something else is left out with a message. Prints Markdown tables, compiled and interpreters apart, each with a
<!-- chart: ... --> line for bench/marks.py and bench/charts.py.
"""
import glob, os, platform, shutil, subprocess, sys, tempfile
from common import FLEDGE, RUNS, STAT_NAME, sh, measure, lines, tokens, machine
import langs  # bench/langs.py: C#, Java, Kotlin, Go, Swift, Zig

# "fledge --release no-asm": the same release program with FLEDGE_NO_ASM=1, so without the hand-written vector code
# (NEON, SSE2, AVX2; src/runtime.c "simd"); only for modules that use it (run(..., asm=True)).
NOASM = "fledge --release no-asm"
# W.cs, W.java, W.kt, W.go, W.swift, W.zig (or a folder of that name, e.g. W.go/ with go.mod) are built by bench/langs.py;
# a language whose toolchain is missing, or whose build fails, is left out with a message
COMPILED = ["fledge --release", NOASM, "fledge", "rust", "c", "c++", *langs.COLS]
INTERP = ["fledge interp", "fledge run", "python", "php", "node", "bun", "lua", "luajit", "ruby"]
# interpreter -> (file extension, command); a missing program is left out
def newest_python():
    """the newest Python 3 on PATH: 3.11 and later have tomllib"""
    return next((p for v in range(20, 10, -1) if (p := shutil.which(f"python3.{v}"))), sys.executable)


TOOLS = {"python": ("py", [newest_python(), "-I"]), "php": ("php", ["php", "-d", "memory_limit=-1"]), "node": ("js", ["node"]), "bun": ("js", ["bun"]),
         "lua": ("lua", ["lua"]), "luajit": ("lua", ["luajit"]),
         "ruby": ("rb", ["/opt/homebrew/bin/ruby" if os.path.exists("/opt/homebrew/bin/ruby") else "ruby"])}
SRC = ["fledge", "rust", "c", "c++", "C#", "Java", "Kotlin", "Go", "Swift", "Zig", "python", "php", "js", "lua", "ruby"]


def src_size(path):
    """lines / tokens of a source file, or of all sources of a folder (without build files such as Package.swift)"""
    fs = [f for f in sorted(glob.glob(os.path.join(path, "*"))) if f.endswith((".go", ".swift", ".zig", ".cs", ".java", ".kt"))
          and os.path.basename(f) != "Package.swift"] if os.path.isdir(path) else [path]
    return f"{sum(lines(f) for f in fs)} / {sum(tokens(f) for f in fs)}"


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


def table(name, title, unit, rows, caption, fmt="{:.3g}", cols=COMPILED):
    cols = [c for c in cols if any(c in v for _, v in rows)]
    print(f'\n<!-- chart: {name} unit="{unit}" title="{title}" caption="{caption}" -->')
    print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for w, v in rows:
        print(f"| {w} | " + " | ".join(fmt.format(v[c]) if c in v else "–" for c in cols) + " |")


def run(folder, module, notes="", asm=False):
    tmp = tempfile.mkdtemp()
    data = os.path.join(tmp, "data")
    os.makedirs(data)
    if os.path.exists(os.path.join(folder, "gen.py")):
        sh([sys.executable, os.path.join(folder, "gen.py"), data])
    rust = os.path.join(tmp, "rust")
    if shutil.which("cargo") and os.path.exists(os.path.join(folder, "rust", "Cargo.toml")):
        sh(["cargo", "build", "--release", "-q", "--target-dir", rust], cwd=os.path.join(folder, "rust"))
    exts = (".fdg", ".rs", ".c", ".cpp", ".py", ".php", ".js", ".lua", ".rb")
    work = sorted({f.rsplit(".", 1)[0] for f in os.listdir(folder) if f.endswith(exts) and f != "gen.py"} - {"bench"})
    rows = {k: [] for k in ("time", "mem", "size", "itime", "imem", "src")}
    for w in work:
        exe, src = {}, {}
        p = os.path.join(folder, w)
        if os.path.exists(p + ".fdg"):
            for mode, col in (["--release"], "fledge --release"), ([], "fledge"):
                exe[col] = os.path.join(tmp, f"{w}-{col.replace(' ', '')}")
                sh([FLEDGE, "build", *mode, p + ".fdg", "-o", exe[col]])
            src["fledge"] = p + ".fdg"
            if asm:
                cmds_noasm = ["env", "FLEDGE_NO_ASM=1", exe["fledge --release"]]  # env execs the program: same process
        if os.path.exists(os.path.join(rust, "release", w)) and os.path.exists(p + ".rs"):
            exe["rust"] = os.path.join(rust, "release", w)
            src["rust"] = p + ".rs"
        if os.path.exists(p + ".c") and (flags := c_flags(p + ".c")) is not None:
            exe["c"] = os.path.join(tmp, w + "-c")
            sh(["clang", "-O3", p + ".c", "-o", exe["c"], *flags, "-lm"])
            src["c"] = p + ".c"
        if os.path.exists(p + ".cpp") and shutil.which("clang++"):
            exe["c++"] = os.path.join(tmp, w + "-cpp")
            sh(["clang++", "-O3", "-std=c++17", p + ".cpp", "-o", exe["c++"]])
            src["c++"] = p + ".cpp"
        cmds = {v: [x, data] for v, x in exe.items()}
        size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
        for lang in langs.available():
            s = langs.source(lang, p)
            if not s:
                continue
            try:
                b = langs.build(lang, s, os.path.join(tmp, f"{w}-{lang.replace(' ', '').replace('#', 'sharp')}"))
            except RuntimeError as e:
                print(f"{module}/{w}: {lang} left out, build failed: {str(e)[:500]}", file=sys.stderr)
                continue
            cmds[lang] = [*b.cmd, data]
            size[lang] = b.size / 1024
            src[lang.split(" ")[0]] = s
        if asm and "fledge --release" in exe:
            cmds = {**{k: v for k, v in cmds.items() if k == "fledge --release"}, NOASM: [*cmds_noasm, data],
                    **{k: v for k, v in cmds.items() if k != "fledge --release"}}
        if os.path.exists(p + ".fdg"):
            cmds["fledge interp"] = [FLEDGE, "run", "--interpret", p + ".fdg", data]
            cmds["fledge run"] = [FLEDGE, "run", p + ".fdg", data]
        for v, (ext, cmd) in TOOLS.items():
            if os.path.exists(f"{p}.{ext}") and shutil.which(cmd[0]):
                cmds[v] = [*cmd, f"{p}.{ext}", data]
                src[{"py": "python"}.get(ext, ext) if ext != "rb" else "ruby"] = f"{p}.{ext}"
        want = None
        for v, c in list(cmds.items()):  # one run each first: macOS checks a new program on its first start
            r = subprocess.run(c, capture_output=True, text=True)
            want = want if want is not None else (r.stdout.strip() if r.returncode == 0 else None)
            if r.returncode or r.stdout.strip() != want:
                print(f"{module}/{w}: {v} left out: {'exit code ' + str(r.returncode) if r.returncode else 'other output'}"
                      f" {(r.stderr or r.stdout).strip()[:300]}", file=sys.stderr)
                del cmds[v]
        t, mb = measure(cmds)
        part = lambda d, cols: {v: x for v, x in d.items() if v in cols}
        rows["time"].append((w, part(t, COMPILED)))
        rows["mem"].append((w, part(mb, COMPILED)))
        rows["itime"].append((w, part(t, INTERP)))
        rows["imem"].append((w, part(mb, INTERP)))
        rows["size"].append((w, {v: x for v, x in size.items() if v in cmds}))
        rows["src"].append((w, {v: src_size(f) for v, f in src.items()}))
        print(f"{module}/{w}: " + ", ".join(f"{v} {s:.3f} s" for v, s in t.items()), file=sys.stderr, flush=True)
    cap = f"{machine()}; {STAT_NAME if STAT_NAME == 'median' else 'best'} of {RUNS} runs"
    print(f"\n## {module}\n\n{cap}.{(' ' + notes) if notes else ''}")
    print("\n### Compiled: run time, seconds")
    table(f"{module}-time", f"{module}: run time, compiled", " s", rows["time"], cap)
    print("\n### Compiled: peak memory, MB")
    table(f"{module}-memory", f"{module}: peak memory, compiled", " MB", rows["mem"], cap, "{:.1f}")
    print("\n### Compiled: size of the program, KB")
    table(f"{module}-size", f"{module}: program size", " KB", rows["size"], cap, "{:.0f}")
    print("\n### Interpreters: run time, seconds (fledge run includes compiling to machine code)")
    table(f"{module}-interp-time", f"{module}: run time, interpreters", " s", rows["itime"], cap, cols=INTERP)
    print("\n### Interpreters: peak memory, MB")
    table(f"{module}-interp-memory", f"{module}: peak memory, interpreters", " MB", rows["imem"], cap, "{:.1f}", cols=INTERP)
    print("\n### Size of the source: lines / tokens\n")
    cols = [c for c in SRC if any(c in v for _, v in rows["src"])]
    print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for w, v in rows["src"]:
        print(f"| {w} | " + " | ".join(v.get(c, "–") for c in cols) + " |")
    shutil.rmtree(tmp, ignore_errors=True)
