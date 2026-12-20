#!/usr/bin/env python3
"""Compare compiled fixed.Q32 feedback with C and Rust.

Run python3 bench/fixed/run.py [--runs 8] [--previous path/to/fledge].
Each row runs 10 million steps. All four Fledge modes take part in short checks.
The measured programs print the final raw value and the XOR of all raw states.
"""
import argparse
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time

if os.name != "nt":
    import resource

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import native
from marks import mark_row
from samples import paired_medians

FLEDGE = str(HERE.parents[1] / "target/release/fledge")
SOURCE = str(HERE / "feedback.fdg")
CASES = {
    "damped": (-4294954321, -76543210123456),
    "growing": (4294967353, 25000000000),
    "saturated": (-(1 << 63), -(1 << 63)),
}


def build(folder, previous):
    compilers = {
        "Fledge release": [FLEDGE, "build", "--release", SOURCE],
        "Fledge build": [FLEDGE, "build", SOURCE],
        "C": ["cc", "-O3", str(HERE / "feedback.c")],
        "Rust": ["rustc", "-Copt-level=3", "-Ccodegen-units=1", str(HERE / "feedback.rs")],
    }
    if previous:
        compilers["Previous build"] = [previous, "build", SOURCE]
    programs = {}
    for i, (name, command) in enumerate(compilers.items()):
        exe = os.path.join(folder, f"feedback-{i}")
        subprocess.run([*command, "-o", exe], check=True, stdout=sys.stderr)
        native.check([exe])
        programs[name] = [exe]
    return programs


def reference(n, gain, x):
    """Integer oracle. The product rounds toward zero before the first clamp."""
    def sat(v):
        return min(max(v, -(1 << 63)), (1 << 63) - 1)

    checksum = 0
    for i in range(n):
        p = x * gain
        product = sat((abs(p) >> 32) * (-1 if p < 0 else 1))
        drive = (i * 3571 & 0xffffffff) - (1 << 31)
        x = sat(product + drive)
        checksum ^= x
    return f"{x}\n{checksum}"


def check(programs):
    cmds = dict(programs)
    cmds["Fledge JIT"] = [FLEDGE, "run", SOURCE]
    cmds["Fledge interpreter"] = [FLEDGE, "run", "--interpret", SOURCE]
    for args in [(0, 0, 1), (1, -1, 1), (5, (1 << 63) - 1, -(1 << 63)),
                 *((4096, g, x) for g, x in CASES.values())]:
        expected = reference(*args)
        for name, cmd in cmds.items():
            got = subprocess.check_output([*cmd, *map(str, args)], text=True).strip()
            if got != expected:
                sys.exit(f"{name} {args} gave {got!r}, expected {expected!r}")


def child_cpu():
    if os.name == "nt":
        return 0
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return usage.ru_utime + usage.ru_stime


def measure(programs, args, runs):
    cpu = {cmd[0]: [] for cmd in programs.values()}

    def timed(cmd):
        before = child_cpu()
        start = time.perf_counter()
        out = subprocess.check_output(cmd)
        elapsed = time.perf_counter() - start
        cpu[cmd[0]].append(child_cpu() - before)
        return elapsed, out

    cmds = {name: [*cmd, *map(str, args)] for name, cmd in programs.items()}
    elapsed = paired_medians(timed, cmds, runs)
    return elapsed, {name: statistics.median(cpu[cmd[0]][1:]) for name, cmd in programs.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runs", type=int, default=8)
    parser.add_argument("--previous", help="previous Fledge compiler for an extra build column")
    opts = parser.parse_args()
    if opts.runs < 1:
        parser.error("--runs must be positive")
    with tempfile.TemporaryDirectory() as folder:
        programs = build(folder, opts.previous)
        check(programs)
        rows = {name: measure(programs, (10_000_000, *args), opts.runs) for name, args in CASES.items()}
    print(f"Q32.32 feedback, 10 million steps, median of {opts.runs} runs after one warm-up.")
    for i, title in enumerate(["Elapsed time", "CPU time"]):
        if i and os.name == "nt":
            continue
        print(f"\n### {title} in milliseconds\n")
        print("| | " + " | ".join(programs) + " |\n|---|" + "---:|" * len(programs))
        for name, results in rows.items():
            cells = mark_row([f"{results[i][p] * 1000:.2f}" for p in programs])
            print(f"| {name} | " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main()
