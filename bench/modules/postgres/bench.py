"""Benchmark of the module postgres: the workloads of this folder in Fledge and other languages (see ../data_workloads.py)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from data_workloads import main

main(os.path.dirname(os.path.abspath(__file__)), "postgres", open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "NOTES.md")).read().strip())
