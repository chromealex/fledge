"""Benchmark of the `config` module: python3 bench/run.py --modules config [runs]"""
import os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from workloads import run  # noqa: E402

run("config", "`toml`: 2.5 MB of TOML, 20,000 `[[servers]]` tables, into structs (`config.read`, the `toml` crate with serde, "
    "Python 3.11 `tomllib` into dicts). `env`: a .env file of 200,000 variables (`config.parse_env`, `dotenvy`, "
    "a loop in Python, which has no .env reader).",
    ["toml", "env"], python=shutil.which("python3.11"))
