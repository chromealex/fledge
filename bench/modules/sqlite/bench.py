"""Benchmark of the module sqlite: the workloads of this folder in Fledge and other languages (see ../data_workloads.py)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from data_workloads import main

# Zig links Homebrew's SQLite, as C and Fledge do; sqlite3.h becomes the module `c` (bench/langs.py)
ZIG = {"zig_libs": ("sqlite3", "c"), "zig_c": ("sqlite3.h",),
       "zig_flags": ("-I/opt/homebrew/opt/sqlite/include", "-L/opt/homebrew/opt/sqlite/lib"),
       # Swift too: `import SQLite3` links libsqlite3, found first in Homebrew's folder
       "swift_flags": ("-I/opt/homebrew/opt/sqlite/include", "-L/opt/homebrew/opt/sqlite/lib")}
main(os.path.dirname(os.path.abspath(__file__)), "sqlite", open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "NOTES.md")).read().strip(),
     lang_opts=ZIG)
