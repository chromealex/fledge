"""Start-up and the allocator (bench/runtime/README.md).

  python3 bench/runtime/bench.py [runs]

Start-up: a program that prints hello, from the start of the process to its end. "Again" is the usual start; for "new
file" each run gets a fresh copy of the program, which the system has not seen or checked before.
Allocator: churn.*, where each of T threads makes 20 million nodes (a struct, a text and an array) and keeps the newest 1000.
The work per thread is the same for every T, so a perfect allocator needs the same time for all.
"""
import os, shutil, statistics, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "modules"))
from common import FLEDGE, RUNS, sh, once, measure, table, machine

HERE = os.path.dirname(os.path.abspath(__file__))
HELLO = os.path.join(HERE, "..", "hello")
TMP = tempfile.mkdtemp()
CORES = os.cpu_count() or 1
THREADS = [t for t in (1, 2, 4, 8, 16, 28) if t <= CORES]
STARTS = max(RUNS, 20)


def build(name, folder):
    """the programs of one source: version -> path"""
    out = {}
    for version, cmd in {
        "Fledge --release": [FLEDGE, "build", "--release", os.path.join(folder, name + ".fdg"), "-o"],
        "Fledge build": [FLEDGE, "build", os.path.join(folder, name + ".fdg"), "-o"],
        "C": ["clang", "-O2", os.path.join(HERE, name + ".c"), "-lpthread", "-o"],
        "Rust": ["rustc", "-O", os.path.join(HERE, name + ".rs"), "-o"],
        "Go": ["go", "build", "-o"],
    }.items():
        if version != "Fledge --release" and version != "Fledge build" and not shutil.which(cmd[0]):
            continue
        exe = os.path.join(TMP, f"{name}-{version.replace(' ', '')}")
        sh([*cmd, exe] + ([os.path.join(HERE, name + ".go")] if version == "Go" else []))
        out[version] = exe
    return out


def fresh(exe):
    """seconds of the first start of a copy, which goes away afterwards"""
    copy = os.path.join(TMP, "copy")
    shutil.copyfile(exe, copy)
    os.chmod(copy, 0o755)
    s, _, out = once([copy])
    os.remove(copy)
    if out != "hello":
        sys.exit(f"{exe}: printed {out!r}")
    return s


def start():
    exes = build("hello", HELLO)
    cmds = {v: [e] for v, e in exes.items()}
    cmds["Fledge run"] = [FLEDGE, "run", os.path.join(HELLO, "hello.fdg")]
    for v, tool, ext in ("Node.js", "node", "js"), ("Python", "python3", "py"):
        if shutil.which(tool):
            cmds[v] = [tool, os.path.join(HELLO, "hello." + ext)]
    measure(cmds, 1)  # the first start of each
    again, mb = measure(cmds, STARTS)
    first = {v: [] for v in exes}
    for _ in range(STARTS):
        for v, e in exes.items():
            first[v].append(fresh(e))
    ms = lambda d: {v: s * 1000 for v, s in d.items()}
    table(f"Start-up: hello, milliseconds (median of {STARTS})",
          [("again", ms(again)), ("new file", ms({v: statistics.median(x) for v, x in first.items()}))], [*cmds], chart="runtime-start", unit=" ms")
    table("Start-up: peak memory, MB", [("hello", mb)], [*cmds], chart="runtime-start-memory", unit=" MB")


def churn():
    exes = build("churn", HERE)
    times, memory = [], []
    for t in THREADS:
        s, mb = measure({v: [e, str(t)] for v, e in exes.items()})
        times.append((f"{t} threads" if t > 1 else "1 thread", s))
        memory.append((times[-1][0], mb))
        print(f"churn, {t}: done", file=sys.stderr, flush=True)
    table("Allocator: 20M nodes per thread, seconds", times, [*exes], chart="runtime-churn", unit=" s")
    table("Allocator: peak memory, MB", memory, [*exes], "{:.1f}", chart="runtime-churn-memory", unit=" MB")


if __name__ == "__main__":
    print(f"## runtime\n\n{machine()}; median of {RUNS} runs.")
    try:
        start()
        churn()
    finally:
        shutil.rmtree(TMP, ignore_errors=True)
