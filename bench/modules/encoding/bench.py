"""Benchmark of the module encoding: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: numbers.py would hide a module of Python
from workloads import run

NOTES = 'Base64 and hex of 32 MB and back (Rust: crates base64 0.22, hex 0.4); 4 million u32 and f64 to bytes and back (numbers). Lua has neither base64 nor hex; LuaJIT has no string.pack.'
run(os.path.dirname(os.path.abspath(__file__)), "encoding", NOTES, asm=True)
