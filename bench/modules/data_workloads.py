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
import native  # noqa: E402
