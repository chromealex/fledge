#!/usr/bin/env python3
"""Benchmarks of the module encoding: the workloads of this folder, through bench/modules/workloads.py. Usage: bench.py [runs]"""
import os, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import workloads

workloads.main(["encoding", *sys.argv[1:]])
