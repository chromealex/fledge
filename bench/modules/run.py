#!/usr/bin/env python3
"""Runs the benchmarks of standard modules: bench/modules/NAME/bench.py. Usage: run.py [NAME...] [runs] [--min]"""
import os, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
names = [a for a in sys.argv[1:] if not a.isdigit() and a != "--min"]
runs = [a for a in sys.argv[1:] if a.isdigit() or a == "--min"]
names = names or sorted(d for d in os.listdir(HERE) if os.path.exists(os.path.join(HERE, d, "bench.py")))
bad = 0
for n in names:
    bad |= subprocess.run([sys.executable, os.path.join(HERE, n, "bench.py"), *runs]).returncode
sys.exit(bad)
