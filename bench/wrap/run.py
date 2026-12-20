#!/usr/bin/env python3
"""What the overflow checks of int cost: a sum of 4,096 products, a million times, with them and without
(`unchecked`, spec/numbers.md).  Usage: run.py [FLEDGE]   prints the table of README.md"""
import os
import shutil
import subprocess
import sys
import tempfile
import time

here = os.path.dirname(os.path.abspath(__file__))
fledge = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "../../target/release/fledge"))
d = tempfile.mkdtemp()
cc = ["clang", "-O3", "-mcpu=native", "-fwrapv", here + "/dot.c"]
rust = ["rustc", "-C", "opt-level=3", "-C", "target-cpu=native", here + "/dot.rs"]
rows = [  # language, without checks, with checks
    ("Fledge release", [fledge, "build", "--release", here + "/wraps.fdg"], [fledge, "build", "--release", here + "/stops.fdg"]),
    ("Fledge fast", [fledge, "build", here + "/wraps.fdg"], [fledge, "build", here + "/stops.fdg"]),
    ("C", cc, cc + ["-DSTOPS"]),
    ("Rust", rust, rust + ["-C", "overflow-checks=on"]),
    ("Go", ["go", "build", "DOT"], None),
]
outs = set()


def best(cmd, name):
    if not cmd or not (shutil.which(cmd[0]) or os.path.exists(cmd[0])):
        return "-"
    exe = os.path.join(d, name)
    cmd = ["go", "build", "-o", exe, here + "/dot.go"] if cmd[0] == "go" else cmd + ["-o", exe]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
    t = []
    for _ in range(5):
        s = time.perf_counter()
        outs.add(subprocess.run([exe], check=True, capture_output=True, text=True).stdout)
        t.append(time.perf_counter() - s)
    return f"{min(t):.3g}"


print("load", os.getloadavg())
print("| Seconds | wraps | stops |\n|---|---|---|")
for i, (n, a, b) in enumerate(rows):
    print(f"| {n} | {best(a, f'a{i}')} | {best(b, f'b{i}')} |")
assert len(outs) == 1, outs
shutil.rmtree(d)
