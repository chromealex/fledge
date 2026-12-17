"""Benchmark of the module time: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from workloads import run

NOTES = 'A million times formatted (format) and parsed with offsets (parse); 10 million readings of each clock (now). Rust: chrono 0.4; C: strftime, strptime, timegm of the system, slow on macOS. Lua has no clock in milliseconds and no parser.'
run(os.path.dirname(os.path.abspath(__file__)), "time", NOTES)
