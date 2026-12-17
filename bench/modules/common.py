"""Shared by the module benchmarks (bench/modules/NAME/bench.py): measuring, tables, sizes of programs.

A bench.py builds its versions, calls `measure` for each workload and prints tables with `table`.
Run one with `python3 bench/run.py --modules NAME [runs]`, all with `python3 bench/run.py --modules`.
"""
import os, platform, re, statistics, subprocess, sys, tempfile, time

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


def table(title, rows, cols, fmt="{:.3g}"):
    """rows: (name, {column: value}); a missing value is shown as –"""
    print(f"\n### {title}\n\n| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for name, vals in rows:
        print(f"| {name} | " + " | ".join(fmt.format(vals[c]) if c in vals else "–" for c in cols) + " |")


def lines(path):
    """lines of code without comments and blank lines"""
    mark = "#" if path.endswith(".py") else "//"
    n = 0
    for l in open(path):
        l = l.strip()
        if l and not l.startswith(mark):
            n += 1
    return n


def tokens(path):
    """rough count of tokens: words, numbers and each other character"""
    text = "\n".join(l for l in open(path) if not l.strip().startswith("#" if path.endswith(".py") else "//"))
    return len(re.findall(r"[A-Za-z_][A-Za-z_0-9]*|\d+|\S", text))


def machine():
    cpu = platform.processor() or platform.machine()
    if platform.system() == "Darwin":
        cpu = sh(["sysctl", "-n", "machdep.cpu.brand_string"])
    return f"{cpu}, {platform.system()} {platform.release()}, {time.strftime('%Y-%m-%d')}, load {os.getloadavg()[0]:.1f}"
