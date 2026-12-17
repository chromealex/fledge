"""Benchmark of the `terminal` module: colouring texts and making progress bars.

Compiled: Fledge, C (snprintf), Rust (the colored and strip-ansi-escapes crates). Interpreters
(bench/modules/interpreters.py): Fledge's interpreter and JIT, Python, PHP, Node.js, Bun, Lua, LuaJIT and Ruby
with ANSI codes in strings and a regex or pattern to strip them.

Workloads, 1M each: `style` makes a bold green text and a number on blue, strips the codes again and counts the
bytes; `progress` makes progress bars of 40 cells and counts their bytes. All print the same count.
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine
from interpreters import interpreter_tables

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

cols = list(exe)
times, memory = [], []
for w in ["style", "progress"]:
    t, mb = measure({v: [x, w, str(N)] for v, x in exe.items()})
    times.append((f"{w}, 1M", t))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## terminal\n\n{machine()}; median of {RUNS} runs.")
table("terminal: run time, seconds", times, cols, chart="terminal-run-time", unit=" s")
table("terminal: peak memory, MB", memory, cols, "{:.1f}", chart="terminal-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("terminal: size of the program, KB", [("term", size)], cols, "{:.0f}", chart="terminal-size", unit=" KB")
src = {"fledge --release": "term.fdg", "c": "term.c", "rust colored": "rust/src/main.rs"}
table("terminal: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                       ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="terminal-source")
interpreter_tables("terminal", HERE, "term", [(f"{w}, 1M", [w, str(N)]) for w in ["style", "progress"]])
shutil.rmtree(TMP, ignore_errors=True)
