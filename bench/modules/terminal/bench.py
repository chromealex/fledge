"""Benchmark of the `terminal` module: colouring texts and making progress bars, in Fledge, C (snprintf), Rust
(the colored and strip-ansi-escapes crates) and Python (f-strings and a regex).

Workloads, 1M each: `style` makes a bold green text and a number on blue, strips the codes again and counts the
bytes; `progress` makes progress bars of 40 cells and counts their bytes. All print the same count.
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
N = 1_000_000

exe = {}
exe["fledge --release"] = os.path.join(TMP, "fr")
sh([FLEDGE, "build", "--release", os.path.join(HERE, "term.fdg"), "-o", exe["fledge --release"]])
exe["fledge"] = os.path.join(TMP, "ff")
sh([FLEDGE, "build", os.path.join(HERE, "term.fdg"), "-o", exe["fledge"]])
exe["c"] = os.path.join(TMP, "c")
sh(["cc", "-O3", os.path.join(HERE, "term.c"), "-o", exe["c"]])
target = os.path.join(TMP, "rust")
sh(["cargo", "build", "--release", "-q", "--target-dir", target], cwd=os.path.join(HERE, "rust"))
exe["rust colored"] = os.path.join(target, "release", "term")

cols = ["fledge --release", "fledge", "fledge run", "c", "rust colored", "python"]
times, memory = [], []
for w in ["style", "progress"]:
    cmds = {v: [x, w, str(N)] for v, x in exe.items()}
    cmds["fledge run"] = [FLEDGE, "run", os.path.join(HERE, "term.fdg"), w, str(N)]
    cmds["python"] = [sys.executable, os.path.join(HERE, "term.py"), w, str(N)]
    t, mb = measure(cmds)
    times.append((f"{w}, 1M", t))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## terminal\n\n{machine()}; median of {RUNS} runs.")
table("terminal: run time, seconds", times, cols, chart="terminal-run-time", unit=" s")
table("terminal: peak memory, MB", memory, cols, "{:.1f}", chart="terminal-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("terminal: size of the program, KB", [("term", size)], ["fledge --release", "fledge", "c", "rust colored"], "{:.0f}", chart="terminal-size", unit=" KB")
src = {"fledge --release": "term.fdg", "c": "term.c", "rust colored": "rust/src/main.rs", "python": "term.py"}
table("terminal: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                       ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="terminal-source")
shutil.rmtree(TMP, ignore_errors=True)
