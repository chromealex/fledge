"""Benchmark of the `json` module: python3 bench/run.py --modules json [runs]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from workloads import run  # noqa: E402

run("json", "Input: 10.5 MB, an array of 32,000 user records (gen.py). `parse`: into dynamic values (`json.parse`, "
    "`serde_json::Value`, `json.load`), then sums of ages and tags. `read`: straight into structs (`json.read([User], text)`, "
    "`#[derive(Deserialize)]`, dataclasses). `write`: read into structs, then write compact JSON.",
    ["parse", "read", "write"])
