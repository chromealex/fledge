"""Shared by the module benchmarks (bench/modules/NAME/bench.py): measuring, tables, sizes of programs.

A bench.py builds its versions, calls `measure` for each workload and prints tables with `table`.
Run one with `python3 bench/run.py --modules NAME [runs]`, all with `python3 bench/run.py --modules`.
"""
import os, platform, re, statistics, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from marks import mark_row  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
FLEDGE = os.path.realpath(os.path.join(HERE, "..", "..", "target", "release", "fledge"))
RUNS = int(next((a for a in sys.argv[1:] if a.isdigit()), 5))


def sh(cmd, cwd=None, env=None):
    """run a build command; stop with its output if it fails"""
    r = subprocess.run(cmd, capture_output=True, text=True, cwd=cwd, env=env)
    if r.returncode:
        sys.exit(f"{' '.join(cmd)}\n{r.stdout}{r.stderr}")
    return r.stdout.strip()


def once(cmd, env=None):
    """seconds, peak memory in MB and output of one run"""
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        t = time.perf_counter()
        p = subprocess.Popen(cmd, stdout=out, stderr=err, env=env)
        _, status, ru = os.wait4(p.pid, 0)  # the rusage of this process alone
        s = time.perf_counter() - t
        p.returncode = os.waitstatus_to_exitcode(status)
        out.seek(0)
        err.seek(0)
        if p.returncode:
            sys.exit(f"{' '.join(cmd)}: exit code {p.returncode}\n{err.read().decode()}")
        kb = ru.ru_maxrss / (1024 if platform.system() == "Darwin" else 1)
        return s, kb / 1024, out.read().decode().strip()


def measure(cmds, runs=RUNS, same=None):
    """cmds: version -> command. Runs all versions in turn, `runs` times, and gives medians of time and memory per
    version. Versions in `same` (all by default) must print the same."""
    t, mb, out = {}, {}, {}
    for _ in range(runs):
        for v, c in cmds.items():
            s, m, o = once(c)
            t.setdefault(v, []).append(s)
            mb.setdefault(v, []).append(m)
            out[v] = o
    check = {v: o for v, o in out.items() if same is None or v in same}
    if len(set(check.values())) > 1:
        sys.exit(f"outputs differ: {check}")
    return {v: statistics.median(x) for v, x in t.items()}, {v: statistics.median(x) for v, x in mb.items()}


def table(title, rows, cols, fmt="{:.3g}", chart=None, unit="", higher=False):
    """rows: (name, {column: value}); a missing value is shown as –. Best and worst of each row are marked
    (bench/marks.py). chart: a name; the line for bench/charts.py is written above the table, so that running
    `bench/marks.py bench/modules/README.md && bench/charts.py bench/modules/README.md` after pasting draws it."""
    print(f"\n### {title}\n")
    if chart:
        name = f"{chart.split('-')[0]}: {title}"  # the module first, as charts of all modules sit in one folder
        print(f'<!-- chart: {chart} unit="{unit}" title="{name}" caption="{machine()}"{" higher" if higher else ""} -->')
    print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for name, vals in rows:
        cells = mark_row([fmt.format(vals[c]) if c in vals else "–" for c in cols], higher_better=higher)
        print(f"| {name} | " + " | ".join(cells) + " |")


# Columns of the "interpreters" tables: the same workload run from source. W.js runs on Node.js and Bun, W.lua on
# Lua 5.4 and LuaJIT. PYTHON, RUBY and LUA (5.4) pick other executables than python3, ruby and lua5.4.
INTERP = ["fledge interp", "fledge run", "python", "php", "node", "bun", "ruby", "lua 5.4", "luajit"]
PHP = ["php", "-d", "memory_limit=-1", "-d", "opcache.enable_cli=1", "-d", "opcache.jit=tracing", "-d", "opcache.jit_buffer_size=64M"]


def interpreters(p, *args, skip=()):
    """column -> command for each version of p (a path without extension) that runs from source and whose
    runtime is installed; columns in skip are left out"""
    import shutil
    cmds = {
        "fledge interp": ([FLEDGE, "run", "--interpret"], ".fdg"),
        "fledge run": ([FLEDGE, "run"], ".fdg"),
        "python": ([os.environ.get("PYTHON", sys.executable), "-I"], ".py"),
        "php": (PHP, ".php"),
        "node": (["node"], ".js"),
        "bun": (["bun"], ".js"),
        "ruby": ([os.environ.get("RUBY", "ruby"), "--yjit"], ".rb"),
        "lua 5.4": ([os.environ.get("LUA", "lua5.4")], ".lua"),
        "luajit": (["luajit"], ".lua"),
    }
    return {v: [shutil.which(c[0]) or c[0], *c[1:], p + ext, *args] for v, (c, ext) in cmds.items()
            if v not in skip and os.path.exists(p + ext) and shutil.which(c[0])}


def lines(path):
    """lines of code without comments and blank lines"""
    mark = comment(path)
    n = 0
    for l in open(path):
        l = l.strip()
        if l and not l.startswith(mark):
            n += 1
    return n


def comment(path):
    """the mark of a line comment in the language of path"""
    return {".py": "#", ".rb": "#", ".lua": "--"}.get(os.path.splitext(path)[1], "//")


def tokens(path):
    """rough count of tokens: words, numbers and each other character"""
    text = "\n".join(l for l in open(path) if not l.strip().startswith(comment(path)))
    return len(re.findall(r"[A-Za-z_][A-Za-z_0-9]*|\d+|\S", text))


def machine():
    cpu = platform.processor() or platform.machine()
    if platform.system() == "Darwin":
        cpu = sh(["sysctl", "-n", "machdep.cpu.brand_string"])
    return f"{cpu}, {platform.system()} {platform.release()}, {time.strftime('%Y-%m-%d')}, load {os.getloadavg()[0]:.1f}"
