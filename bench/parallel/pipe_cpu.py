#!/usr/bin/env python3
"""Measure time to completion and total process CPU for pipe. Run from the repository root."""
import argparse
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import time

if __package__:
    from . import bench
else:
    import bench

COLUMNS = ("Fledge release", "Fledge fast", "Go")
# python3 bench/parallel/ref.py pipe 2000000
EXPECTED = {2_000_000: b"4294963218502592"}


def timed(command, env):
    import resource

    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.monotonic_ns()
    run = subprocess.run(command, env=env, capture_output=True, check=True, timeout=300)
    wall = (time.monotonic_ns() - start) / 1e6
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    user = (after.ru_utime - before.ru_utime) * 1000
    system = (after.ru_stime - before.ru_stime) * 1000
    return run.stdout.strip(), dict(wall_ms=wall, user_ms=user, system_ms=system, cpu_ms=user + system)


def measure(commands, workers, runs):
    if runs < 1:
        raise ValueError("need a measured round after the warm-up")
    size = bench.OWN["pipe"]["full"]
    expected = EXPECTED[size]
    env = bench.env_for(workers)
    samples = []
    for i in range(runs + 1):
        offset = i % len(COLUMNS)
        for col in COLUMNS[offset:] + COLUMNS[:offset]:
            answer, times = timed([*commands[col], str(size)], env)
            if answer != expected:
                raise ValueError(f"{col}, workers={workers}, round={i}: {answer!r}, expected {expected!r}")
            samples.append(dict(round=i, language=col, **times))
    medians = {}
    for col in COLUMNS:
        measured = [s for s in samples if s["language"] == col and s["round"]]
        medians[col] = {key: statistics.median(s[key] for s in measured)
                        for key in ("wall_ms", "cpu_ms", "user_ms", "system_ms")}
    return dict(workers=workers, median=medians, samples=samples)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--out", type=Path, default=Path(bench.OUT) / "pipe-cpu.json")
    args = parser.parse_args()
    if args.runs < 1 or os.name != "posix":
        parser.error("requires POSIX child CPU accounting and at least one measured round")
    built = bench.prepare("pipe", COLUMNS)
    if set(built) != set(COLUMNS):
        raise SystemExit("pipe requires both Fledge builds and Go")
    commands = {col: built[col][0] for col in COLUMNS}
    results = []
    report = dict(machine=platform.platform(), load_before=os.getloadavg(), runs=args.runs,
                  size=bench.OWN["pipe"]["full"], fledge=bench.sh([bench.FLEDGE, "--version"]).strip(),
                  go=bench.sh(["go", "version"]).strip(), results=results)
    for n in bench.THREADS:
        row = measure(commands, n, args.runs)
        results.append(row)
        for col, values in row["median"].items():
            print(f"{n:2d} {col:14s} wall {values['wall_ms']:8.2f} ms  CPU {values['cpu_ms']:8.2f} ms", flush=True)
    report["load_after"] = os.getloadavg()
    args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
