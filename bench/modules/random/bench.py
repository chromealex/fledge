"""Benchmark of the module random: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: numbers.py would hide a module of Python
from workloads import run

NOTES = '50 million random.int(1, 100) (ints) and random.float() (floats); five shuffles of 10 million ints and a million picks (shuffle). Fledge and C: xoshiro256**; Rust: rand 0.9 SmallRng; the others their own generator. They print means, so the sequences need not agree.'
run(os.path.dirname(os.path.abspath(__file__)), "random", NOTES)
