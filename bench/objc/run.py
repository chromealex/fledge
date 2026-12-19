#!/usr/bin/env python3
"""What a call of an Objective-C method costs from Fledge and from Objective-C (macOS): nanoseconds per call.

Both programs call the same methods of the same class (target.c) and print the same answers; the script stops if
one differs. Objective-C is built with the flags that fledge build --release gives to clang.
Values within 3% are a tie, however much the runs vary. When the middle half of a program's runs spreads over more
than 3% of its median, the row is measured with more runs, up to 5 times as many; if that does not help, it is
named as noisy below the table.

Usage: bench/objc/run.py [--runs 5]    prints a markdown table (see bench/objc/README.md)
"""
import argparse, os, platform, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
from marks import mark_row, BEST, WORST, TOL

FLEDGE = os.path.join(HERE, "..", "..", "target", "release", "fledge")
FLAGS = "-O3 -fwrapv -fno-math-errno -ffp-contract=off -fno-unwind-tables -fno-asynchronous-unwind-tables".split()
CASES = {  # case: (row of the table, calls)
    "none": ("no arguments", 100_000_000),
    "object": ("an object", 100_000_000),
    "numbers": ("two integers, two doubles", 100_000_000),
    "struct": ("struct result", 50_000_000),
    "autoreleased": ("autoreleased result", 20_000_000),
}
a = argparse.ArgumentParser()
a.add_argument("--runs", type=int, default=5)
o = a.parse_args()
if sys.platform != "darwin":
    sys.exit("bench/objc needs macOS")


def sh(c):
    r = subprocess.run(c, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{' '.join(c)}\n{r.stdout}{r.stderr}")
    return r.stdout.strip()


def middle(v):
    """the distance between the quartiles"""
    if len(v) < 2:
        return 0.0
    q = statistics.quantiles(v, n=4, method="inclusive")
    return q[2] - q[0]


with tempfile.TemporaryDirectory() as tmp:
    out = lambda n: os.path.join(tmp, n)
    src = lambda n: os.path.join(HERE, n)
    sh([FLEDGE, "build", "--release", src("calls.fdg"), "-o", out("release")])
    sh([FLEDGE, "build", src("calls.fdg"), "-o", out("fast")])
    arch = ["-arch", "x86_64" if platform.machine() == "x86_64" else "arm64"]
    sh(["clang", *arch, *FLAGS, "-c", src("target.c"), "-o", out("target.o")])
    sh(["clang", *arch, *FLAGS, "-fobjc-arc", src("calls.m"), out("target.o"), "-framework", "Foundation", "-o", out("objc")])
    progs = {"Fledge release": out("release"), "Fledge fast": out("fast"), "Objective-C": out("objc")}
    print(f"{BEST} best in row, {WORST} worst in row; values within 3% of each other count as a tie.")
    noisy = []
    print(f'\n<!-- chart: objc-calls unit=" ns" title="Calls of Objective-C methods" '
          f'caption="{platform.machine()} Darwin, {time.strftime("%Y-%m-%d")}, median of at least {o.runs} runs" -->')
    print("| | " + " | ".join(progs) + " |\n|---|" + "---:|" * len(progs))
    for case, (row, n) in CASES.items():
        t, answers = {p: [] for p in progs}, {}
        while True:
            for _ in range(o.runs):  # interleaved, so slow moments hit everyone
                for p, path in progs.items():
                    ns, answer = sh([path, case, str(n)]).split()
                    t[p].append(int(ns) / n)
                    if answers.setdefault(p, answer) != answer or len(set(answers.values())) != 1:
                        sys.exit(f"{case}: answers differ: {answers}, {p} now {answer}")
            runs = len(t["Objective-C"])
            med = {p: statistics.median(v) for p, v in t.items()}
            spread = max(middle(v) / med[p] for p, v in t.items())
            if spread <= TOL or runs >= 5 * o.runs:
                break
        if spread > TOL:
            noisy.append(f"{row} ({spread:.0%} after {runs} runs)")
        print(f"{case}: {runs} runs, spread {spread:.1%}", {p: [round(x, 2) for x in v] for p, v in t.items()}, file=sys.stderr, flush=True)
        print(f"| {row} | " + " | ".join(mark_row([f"{med[p]:.3g}" for p in progs])) + " |")
    if noisy:
        print("\nNoisy rows, whose runs spread by more than 3%: " + ", ".join(noisy) + ".")
