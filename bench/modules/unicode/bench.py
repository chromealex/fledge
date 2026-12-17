"""Benchmark of the module unicode: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: numbers.py would hide a module of Python
from workloads import run

NOTES = 'Upper and lower case of 16 MB in nine scripts (case), NFC of the same text decomposed (nfc), code points, display width and letters (count). Rust: std, unicode-normalization 0.1, unicode-width 0.2. C and Lua have no Unicode tables without a library such as ICU.'
run(os.path.dirname(os.path.abspath(__file__)), "unicode", NOTES)
