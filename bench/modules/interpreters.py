"""The interpreters table of a module benchmark: the same workload in Fledge's interpreter (`fledge run
--interpret`), Fledge's JIT (`fledge run`, for reference), Python, PHP, Node.js, Bun, Lua, LuaJIT and Ruby.

A folder has one program per language with the same name, NAME.fdg, NAME.py, NAME.php, NAME.js, NAME.lua (for
Lua and LuaJIT) and NAME.rb, each taking the same arguments. Languages whose program or command is missing are
left out. `versions(folder, name)` gives the commands; `interpreter_tables` measures and prints the tables.
"""
import os, shutil, sys
from common import FLEDGE, RUNS, measure, table, lines, tokens

LANGS = [  # column, command, file ending
    ("fledge interp", [FLEDGE, "run", "--interpret"], "fdg"),
    ("fledge run", [FLEDGE, "run"], "fdg"),
    ("python", [sys.executable], "py"),
    ("php", ["php", "-d", "memory_limit=-1"], "php"),
    ("node", ["node"], "js"),
    ("bun", ["bun"], "js"),
    ("lua", ["lua"], "lua"),
    ("luajit", ["luajit"], "lua"),
    ("ruby", ["ruby"], "rb"),
]


def versions(folder, name):
    """column -> command without the arguments, for the languages that are there"""
    out = {}
    for col, cmd, ext in LANGS:
        path = os.path.join(folder, f"{name}.{ext}")
        if os.path.exists(path) and shutil.which(cmd[0]):
            out[col] = cmd + [path]
    return out


def interpreter_tables(module, folder, name, work, same=None, chart_prefix=None, tol=None):
    """work: [(row label, args)] or [(row label, args, same of this row)]. same: columns that must print the same (all
    by default).
    tol: numbers in the outputs may differ by this relative amount (f32 in Fledge, f64 in the others).
    Prints the run time and memory tables of the interpreters, and the size of their sources."""
    vs = versions(folder, name)
    times, memory = [], []
    for label, args, *row_same in work:
        t, mb = measure({v: c + args for v, c in vs.items()}, same=row_same[0] if row_same else same, tol=tol)
        times.append((label, t))
        memory.append((label.split(",")[0], mb))
        print(f"{module} interpreters, {label}: done", file=sys.stderr, flush=True)
    cols = [c for c, _, _ in LANGS if c in vs]
    p = chart_prefix or module
    table(f"{module}, interpreters: run time, seconds", times, cols, chart=f"{p}-interp-run-time", unit=" s")
    table(f"{module}, interpreters: peak memory, MB", memory, cols, "{:.1f}", chart=f"{p}-interp-memory", unit=" MB")
    src = {}
    for col, _, ext in LANGS:
        path = os.path.join(folder, f"{name}.{ext}")
        if col in vs and col not in ("fledge run", "luajit", "bun"):
            src[col] = path
    table(f"{module}, interpreters: size of the source", [("lines", {v: lines(f) for v, f in src.items()}),
                                                          ("tokens", {v: tokens(f) for v, f in src.items()})],
          list(src), "{:.0f}", chart=f"{p}-interp-source")
