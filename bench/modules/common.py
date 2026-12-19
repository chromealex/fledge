"""Shared by the module benchmarks (bench/modules/NAME/bench.py): measuring, tables, sizes of programs.

A bench.py builds its versions, calls `measure` for each workload and prints tables with `table`.
Run one with `python3 bench/run.py --modules NAME [runs]`, all with `python3 bench/run.py --modules`.
"""
import os, platform, re, statistics, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from marks import mark_row  # noqa: E402
import builds  # noqa: E402
import native  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
FLEDGE = os.path.realpath(os.path.join(HERE, "..", "..", "target", "release", "fledge"))
RUNS = int(next((a for a in sys.argv[1:] if a.isdigit()), 5))
# --min: the best of the runs instead of the median, for a busy machine
STAT, STAT_NAME = (min, "min") if "--min" in sys.argv[1:] else (statistics.median, "median")


def sh(cmd, cwd=None, env=None):
    """run a build command; stop with its output if it fails"""
    r = builds.run(cmd, capture_output=True, text=True, cwd=cwd, env=env)
    if r.returncode:
        sys.exit(f"{' '.join(cmd)}\n{r.stdout}{r.stderr}")
    return r.stdout.strip()


def once(cmd, env=None):
    """seconds, peak memory in MB and output of one run"""
    native.check(cmd)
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


def close(a, b, tol):
    """the same text, numbers within a relative tolerance"""
    x, y = a.split(), b.split()
    if len(x) != len(y):
        return False
    for u, v in zip(x, y):
        try:
            fu, fv = float(u), float(v)
        except ValueError:
            if u != v:
                return False
            continue
        if abs(fu - fv) > tol * max(abs(fu), abs(fv), 1.0):
            return False
    return True


def measure(cmds, runs=RUNS, same=None, tol=None):
    """cmds: version -> command. Runs all versions in turn, `runs` times, and gives medians (or with --min the best)
    of time and memory per version. Versions in `same` (all by default) must print the same; with `tol`, numbers
    in the output may differ by that relative amount."""
    t, mb, out = {}, {}, {}
    for _ in range(runs):
        for v, c in cmds.items():
            s, m, o = once(c)
            t.setdefault(v, []).append(s)
            mb.setdefault(v, []).append(m)
            out[v] = o
    check = {v: o for v, o in out.items() if same is None or v in same}
    first = next(iter(check.values()), "")
    if any(not (o == first or tol and close(o, first, tol)) for o in check.values()):
        sys.exit(f"outputs differ: {check}")
    return {v: STAT(x) for v, x in t.items()}, {v: STAT(x) for v, x in mb.items()}


def table(title, rows, cols, fmt="{:.3g}", chart=None, unit="", higher=False):
    """rows: (name, {column: value}); a missing value is shown as –. Best and worst of each row are marked
    (bench/marks.py). chart: a name; the line for bench/charts.py is written above the table, so that running
    `bench/marks.py bench/modules/README.md && bench/charts.py bench/modules/README.md` after pasting draws it."""
    print(f"\n### {title}\n")
    if chart:
        print(f'<!-- chart: {chart} unit="{unit}" title="{title}" caption="{machine()}"{" higher" if higher else ""} -->')
    print("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for name, vals in rows:
        cells = mark_row([fmt.format(vals[c]) if c in vals else "–" for c in cols], higher_better=higher)
        print(f"| {name} | " + " | ".join(cells) + " |")


def comment(path):
    """how a line comment starts in the language of path"""
    return "#" if path.endswith((".py", ".rb")) else "--" if path.endswith(".lua") else "//"


def lines(path):
    """lines of code without comments and blank lines"""
    mark = comment(path)
    n = 0
    for l in open(path):
        l = l.strip()
        if l and not l.startswith(mark):
            n += 1
    return n


def tokens(path):
    """rough count of tokens: words, numbers and each other character"""
    text = "\n".join(l for l in open(path) if not l.strip().startswith(comment(path)))
    return len(re.findall(r"[A-Za-z_][A-Za-z_0-9]*|\d+|\S", text))


def machine():
    cpu = platform.processor() or platform.machine()
    if platform.system() == "Darwin":
        cpu = sh(["sysctl", "-n", "machdep.cpu.brand_string"])
    return f"{cpu}, {platform.system()} {platform.release()}, {time.strftime('%Y-%m-%d')}, load {os.getloadavg()[0]:.1f}"
