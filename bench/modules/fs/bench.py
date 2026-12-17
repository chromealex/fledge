"""Benchmark of the `fs` module: python3 bench/run.py --modules fs [runs]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from workloads import run  # noqa: E402

run("fs", "A tree of 20,000 files of 0–2,000 bytes in 200 folders (gen.py). `walk`: every file and its size "
    "(`fs.walk` and `fs.info`, `walkdir`, `os.walk`, `nftw` in C). `copy`: copy the tree, count the copies, remove them "
    "(`fs.copy` and `fs.remove`, `walkdir` with `std::fs`, `shutil`).",
    ["walk", "copy"])
