"""Benchmark of the module time: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: numbers.py would hide a module of Python
from workloads import run

NOTES = 'A million times formatted (format) and parsed with offsets (parse); 10 million readings of each clock (now). Rust: chrono 0.4; C: strftime, strptime, timegm of the system, slow on macOS. Lua has no clock in milliseconds and no parser. parse: Fledge reads the file line by line with fs.lines, as C with fgets (before 18 December 2026: split of read_file).'
run(os.path.dirname(os.path.abspath(__file__)), "time", NOTES)
