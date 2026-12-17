"""Benchmark of the module config: the workloads of this folder (see ../workloads.py)."""
import os, sys
sys.path[0] = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # not this folder: json.py or log/text.py could hide a module of Python
from workloads import run

NOTES = 'toml: 2.5 MB of TOML, 20,000 [[servers]] tables, into structs (config.read, the toml crate with serde, tomllib, Bun.TOML; PHP, Node, Ruby and Lua have no TOML reader). env: a .env file of 200,000 variables (config.parse_env, dotenvy; a 15-line loop in the others, which have no .env reader that returns the values).'
run(os.path.dirname(os.path.abspath(__file__)), "config", NOTES)
