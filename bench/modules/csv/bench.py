"""Benchmark of the module csv: the workloads W.fdg, W.rs, W.c and W.py of this folder (see ../workloads.py)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from workloads import run

NOTES = ("A table of 1M rows, 50 MB (gen.py), some fields quoted. Rust: the csv crate (with serde for read); "
         "Python: csv. read: into structs; parse: into rows of texts; write: 1M rows to text, row by row in every language; "
         "stream: a file row by row.")
run(os.path.dirname(os.path.abspath(__file__)), "csv", NOTES)
