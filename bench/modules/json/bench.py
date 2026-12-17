"""Benchmark of the module json: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: json.py or log/text.py could hide a module of Python
from workloads import run

NOTES = '10.5 MB, an array of 32,000 user records (gen.py). parse: into dynamic values, then sums. read: straight into structs (json.read([User], text), serde derive; classes or structs filled from parsed values in the interpreters). write: read into structs, then write compact JSON. Lua has no JSON library.'
run(os.path.dirname(os.path.abspath(__file__)), "json", NOTES)
