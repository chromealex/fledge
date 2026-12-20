#!/usr/bin/env python3
"""Compare Fledge and Go channel round trips from the repository root.

    python3 bench/parallel/channel_latency.py build
    python3 bench/parallel/channel_latency.py measure --blocks 2 --out target/parallel/rtt.json

Run build and measure separately. Each measured block uses all six launch orders.
Each process checks every message and reply, skips the first exchange on each
channel and reports nearest-rank percentiles. The table shows the median of
the process p99s, in microseconds. The JSON retains all percentiles in ns.
"""
import argparse
import hashlib
import itertools
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import time

HERE = Path(__file__).resolve().parent
TARGET = HERE.parents[1] / "target"
OUT = TARGET / "parallel" / "channel-latency"
FDG = HERE / "channel_latency.fdg"
GO = HERE / "go" / "channel_latency.go"
PROGRAMS = {"Fledge release": OUT / "release", "Fledge fast": OUT / "fast", "Go": OUT / "go-channel"}
CASES = (
    (1, 1, 0, 5000), (64, 1, 0, 5000), (1024, 1, 0, 5000), (1024, 1, 2, 100),
    (64, 32, 0, 500), (64, 128, 0, 500), (1024, 32, 0, 500), (1024, 128, 0, 500),
)
CONFIG = ("capacity", "messages", "gap_ms", "samples")
PERCENTILES = ("p50_ns", "p95_ns", "p99_ns")
# One sender and one receiver. Go can schedule both simultaneously.
SETTINGS = {"FLEDGE_THREADS": "2", "GOMAXPROCS": "2"}


def fingerprints():
    return {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in (FDG, GO, *PROGRAMS.values())}


def build(fledge):
    OUT.mkdir(parents=True, exist_ok=True)
    for name, flags in (("Fledge release", ["--release"]), ("Fledge fast", [])):
        subprocess.run([fledge, "build", *flags, FDG, "-o", PROGRAMS[name]], check=True)
    subprocess.run(["go", "build", "-o", PROGRAMS["Go"], GO], check=True)
    info = dict(fledge=subprocess.check_output([fledge, "--version"], text=True).strip(),
                go=subprocess.check_output(["go", "version"], text=True).strip(), sha256=fingerprints())
    (OUT / "build.json").write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")


def parse(text):
    lines = text.splitlines()
    if len(lines) != 1 + len(CASES) or lines[0].split() != [*CONFIG, *PERCENTILES]:
        raise ValueError("unexpected latency header or number of rows")
    result = []
    for case, line in zip(CASES, lines[1:]):
        values = tuple(map(int, line.split()))
        if len(values) != 7 or values[:4] != case or not 0 < values[4] <= values[5] <= values[6]:
            raise ValueError(f"invalid latency row for {case}: {line}")
        result.append(dict(zip(PERCENTILES, values[4:])))
    return result


def summarize(rounds):
    measured = [run["results"] for run in rounds if run["round"] > 0]
    if not measured:
        raise ValueError("missing measured rounds")
    rows = []
    for i, case in enumerate(CASES):
        medians = {name: {p: statistics.median(r[name][i][p] for r in measured)
                          for p in PERCENTILES} for name in PROGRAMS}
        wins = {name: sum(r[name][i]["p99_ns"] < r["Go"][i]["p99_ns"] for r in measured)
                for name in PROGRAMS if name != "Go"}
        rows.append(dict(zip(CONFIG, case), median=medians, p99_wins_vs_go=wins))
    return rows


def launch_orders():
    # Pair each permutation with its reverse, so each language starts
    # before each competitor once in every pair of rounds.
    return [order for p in itertools.permutations(PROGRAMS) if p[0] < p[-1] for order in (p, p[::-1])]


def measure(blocks, out):
    info = json.loads((OUT / "build.json").read_text(encoding="utf-8"))
    if info["sha256"] != fingerprints():
        raise ValueError("source or binary changed since build, rebuild before measuring")
    orders = launch_orders()
    schedule = [tuple(PROGRAMS)]  # process warm-up
    for block in range(blocks):
        schedule.extend(reversed(orders) if block % 2 else orders)
    env = dict(os.environ, **SETTINGS)
    stamp = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    rounds = []
    for i, order in enumerate(schedule):
        run = dict(round=i, order=order, results={})
        if hasattr(os, "getloadavg"):
            run["load"] = os.getloadavg()
        for name in order:
            text = subprocess.check_output([PROGRAMS[name]], env=env, text=True, timeout=120)
            run["results"][name] = parse(text)
        rounds.append(run)
    rows = summarize(rounds)
    report = dict(start=stamp, machine=platform.platform(), build=info, settings=SETTINGS,
                  measured_rounds=len(rounds)-1, rounds=rounds, rows=rows)
    out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print("capacity messages gap_ms samples   release_us    fast_us      Go_us  (median p99)")
    for r in rows:
        print(" ".join(f"{r[k]:8}" for k in CONFIG),
              " ".join(f"{r['median'][name]['p99_ns'] / 1000:10.3f}" for name in PROGRAMS))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    cmds = parser.add_subparsers(dest="action", required=True)
    compile_cmd = cmds.add_parser("build")
    compile_cmd.add_argument("--fledge", type=Path, default=TARGET / "release" / "fledge")
    run = cmds.add_parser("measure")
    run.add_argument("--blocks", type=int, default=2, help="six measured rounds per block")
    run.add_argument("--out", type=Path, default=OUT / "results.json")
    args = parser.parse_args()
    if args.action == "build":
        build(args.fledge)
    elif args.blocks < 1:
        parser.error("--blocks must be positive")
    else:
        measure(args.blocks, args.out)


if __name__ == "__main__":
    main()
