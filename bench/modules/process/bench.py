"""Benchmark of the module process: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: json.py or log/text.py could hide a module of Python
from workloads import run

NOTES = 'spawn: run echo 1,000 times and keep its output. capture: run cat on a 20 MB file 10 times and keep the output (process.run, std::process::Command, subprocess, spawnSync, proc_open, io.popen, Open3). Starting a process costs about 2 ms on macOS for everyone.'
run(os.path.dirname(os.path.abspath(__file__)), "process", NOTES)
