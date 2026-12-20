#!/usr/bin/env python3
"""Compare Fledge and Go channel round trips from the repository root.

    python3 bench/parallel/channel_latency.py build
    python3 bench/parallel/channel_latency.py measure --blocks 2 --out target/parallel/rtt.json

Run build and measure separately. Add --all to both commands for the same
Rust, C and C++ libraries and compiler flags as pipe. Each block runs all
cyclic shifts in both directions (six rounds by default, twelve with --all).
Each process checks every message and reply, skips the first exchange on each
channel and reports nearest-rank percentiles. The table shows the median of
the process p99s, in microseconds. The JSON retains all percentiles in ns.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import time

HERE = Path(__file__).resolve().parent
TARGET = HERE.parents[1] / "target"
OUT = TARGET / "parallel" / "channel-latency"
FDG = HERE / "channel_latency.fdg"
GO = HERE / "go" / "channel_latency.go"
PROGRAMS = {"Fledge release": OUT / "release", "Fledge fast": OUT / "fast", "Go": OUT / "go-channel"}
ALL_OUT = OUT / "all"
ALL_PROGRAMS = {name: ALL_OUT / exe.name for name, exe in PROGRAMS.items()}
ALL_PROGRAMS.update({"Rust": ALL_OUT / "rust", "C": ALL_OUT / "c", "C++": ALL_OUT / "cpp"})
EXTRA_SOURCES = (HERE / "rust/src/bin/channel_latency.rs", HERE / "c/channel_latency.c", HERE / "cpp/channel_latency.cpp")
CASES = (
    (1, 1, 0, 5000), (64, 1, 0, 5000), (1024, 1, 0, 5000), (1024, 1, 2, 100),
    (64, 32, 0, 500), (64, 128, 0, 500), (1024, 32, 0, 500), (1024, 128, 0, 500),
)
CONFIG = ("capacity", "messages", "gap_ms", "samples")
PERCENTILES = ("p50_ns", "p95_ns", "p99_ns")
# One sender and one receiver. Go can schedule both simultaneously.
SETTINGS = {"FLEDGE_THREADS": "2", "GOMAXPROCS": "2"}


def fingerprints(programs):
    sources = (FDG, GO) if programs == PROGRAMS else (FDG, GO, *EXTRA_SOURCES)
    return {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in (*sources, *programs.values())}


def manifest(programs):
    return programs["Go"].parent / "build.json"


def build(fledge, programs):
    manifest(programs).parent.mkdir(parents=True, exist_ok=True)
    for name, flags in (("Fledge release", ["--release"]), ("Fledge fast", [])):
        subprocess.run([fledge, "build", *flags, FDG, "-o", programs[name]], check=True)
    subprocess.run(["go", "build", "-o", programs["Go"], GO], check=True)
    info = dict(fledge=subprocess.check_output([fledge, "--version"], text=True).strip(),
                go=subprocess.check_output(["go", "version"], text=True).strip())
    if programs != PROGRAMS:
        if __package__:
            from . import bench
        else:
            import bench
        for name, tool in (("Rust", "rustc"), ("C", "clang"), ("C++", "clang++")):
            commands, run = bench.recipe(name, "channel_latency", 2)
            for cmd in commands:
                subprocess.run(cmd, check=True)
            shutil.copy2(run[0], programs[name])
            info[name] = subprocess.check_output([tool, "--version"], text=True).splitlines()[0]
    info["sha256"] = fingerprints(programs)
    manifest(programs).write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")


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


def summarize(rounds, programs=PROGRAMS):
    measured = [run["results"] for run in rounds if run["round"] > 0]
    if not measured:
        raise ValueError("missing measured rounds")
    rows = []
    for i, case in enumerate(CASES):
        medians = {name: {p: statistics.median(r[name][i][p] for r in measured)
                          for p in PERCENTILES} for name in programs}
        wins = {name: sum(r[name][i]["p99_ns"] < r["Go"][i]["p99_ns"] for r in measured)
                for name in programs if name != "Go"}
        rows.append(dict(zip(CONFIG, case), median=medians, p99_wins_vs_go=wins))
    return rows


def launch_orders(programs=PROGRAMS):
    # Balance position and pair order, even with six programs.
    names = tuple(programs)
    orders = []
    for i in range(len(names)):
        shift = names[i:] + names[:i]
        orders.extend((shift, shift[::-1]))
    return orders


def measure(blocks, out, programs):
    info = json.loads(manifest(programs).read_text(encoding="utf-8"))
    if info["sha256"] != fingerprints(programs):
        raise ValueError("source or binary changed since build, rebuild before measuring")
    orders = launch_orders(programs)
    schedule = [tuple(programs)]  # process warm-up
    for block in range(blocks):
        schedule.extend(reversed(orders) if block % 2 else orders)
    env = dict(os.environ, **SETTINGS)
    # Account for the child process, including both threads and every profile.
    if os.name == "posix":
        import resource
    stamp = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    rounds = []
    for i, order in enumerate(schedule):
        run = dict(round=i, order=order, results={})
        if hasattr(os, "getloadavg"):
            run["load"] = os.getloadavg()
        for name in order:
            if os.name == "posix":
                before = resource.getrusage(resource.RUSAGE_CHILDREN)
            text = subprocess.check_output([programs[name]], env=env, text=True, timeout=120)
            if os.name == "posix":
                after = resource.getrusage(resource.RUSAGE_CHILDREN)
                run.setdefault("process", {})[name] = dict(
                    user_ms=(after.ru_utime - before.ru_utime) * 1000,
                    system_ms=(after.ru_stime - before.ru_stime) * 1000)
            run["results"][name] = parse(text)
        rounds.append(run)
    rows = summarize(rounds, programs)
    report = dict(start=stamp, machine=platform.platform(), build=info, settings=SETTINGS,
                  measured_rounds=len(rounds)-1, rounds=rounds, rows=rows)
    out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print("capacity messages gap_ms samples", *(f"{name:>15}" for name in programs), "(median p99 in us)")
    for r in rows:
        print(" ".join(f"{r[k]:8}" for k in CONFIG),
              " ".join(f"{r['median'][name]['p99_ns'] / 1000:15.3f}" for name in programs))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    cmds = parser.add_subparsers(dest="action", required=True)
    compile_cmd = cmds.add_parser("build")
    compile_cmd.add_argument("--fledge", type=Path, default=TARGET / "release" / "fledge")
    run = cmds.add_parser("measure")
    for cmd in (compile_cmd, run):
        cmd.add_argument("--all", action="store_true", help="include Rust, C and C++")
    run.add_argument("--blocks", type=int, help="complete blocks of balanced launch orders")
    run.add_argument("--out", type=Path)
    args = parser.parse_args()
    programs = ALL_PROGRAMS if args.all else PROGRAMS
    if args.action == "build":
        build(args.fledge, programs)
    elif args.blocks is not None and args.blocks < 1:
        parser.error("--blocks must be positive")
    else:
        measure(args.blocks or (1 if args.all else 2), args.out or manifest(programs).with_name("results.json"), programs)


if __name__ == "__main__":
    main()
