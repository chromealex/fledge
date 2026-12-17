"""Benchmark of the module math: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: numbers.py would hide a module of Python
from workloads import run

NOTES = '5 million points through sin, cos, tan, atan2, hypot, asin (trig), and pow, exp, the logarithms and rounding (explog). All compiled versions call libm; Node and Bun have their own sin and cos.'
run(os.path.dirname(os.path.abspath(__file__)), "math", NOTES)
