"""Benchmark of the module fs: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: json.py or log/text.py could hide a module of Python
from workloads import run

NOTES = 'A tree of 20,000 files of 0-2,000 bytes in 200 folders. walk: every file and its size (fs.walk and fs.info, walkdir, nftw in C, os.walk, readdirSync recursive, RecursiveDirectoryIterator, Find). copy: copy the tree, count the copies, remove them. Lua has no folder functions.'
run(os.path.dirname(os.path.abspath(__file__)), "fs", NOTES)
