#!/usr/bin/env python3
"""Fledge against Zero (vercel-labs/zerolang), on the programs of bench/ that Zero can express.

  python3 bench/zero/bench.py [runs]          (default 5; best of the runs, versions interleaved)

ZERO=path/to/zero picks the Zero compiler (default ~/Projects/zero-lang/v0.3.4/zero). Writes bench/zero/results.json.
Each program is built by Fledge (release and fast), Rust, C (clang) and Zero (direct backend, release-fast);
every run is checked against the others' output.
"""
import json, os, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
BENCH = os.path.dirname(HERE)
ROOT = os.path.dirname(BENCH)
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
ZERO = os.environ.get("ZERO", os.path.expanduser("~/Projects/zero-lang/v0.3.4/zero"))
RUNS = int(sys.argv[1]) if len(sys.argv) > 1 else 5
PROGRAMS = ["fib", "collatz"]
os.makedirs(os.path.join(ROOT, "target"), exist_ok=True)
TMP = tempfile.mkdtemp(dir=os.path.join(ROOT, "target"), prefix="zero-bench-")

LAUNCH = os.path.join(TMP, "launch")
open(LAUNCH + ".c", "w").write(r"""
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include "clock.h"
#include <unistd.h>
int main(int argc, char **argv) {
    struct timespec a, b; struct rusage r; int status;
    clock_gettime(STEADY, &a);
    pid_t p = fork();
    if (p == 0) { execv(argv[2], argv + 2); _exit(127); }
    wait4(p, &status, 0, &r);
    clock_gettime(STEADY, &b);
    FILE *f = fopen(argv[1], "w");
#ifdef __APPLE__
    r.ru_maxrss /= 1024;
#endif
    fprintf(f, "%.6f %ld\n", (b.tv_sec - a.tv_sec) + (b.tv_nsec - a.tv_nsec) * 1e-9, r.ru_maxrss);
    fclose(f);
    return WIFEXITED(status) ? WEXITSTATUS(status) : 1;
}""")
subprocess.run(["cc", "-O2", "-I", os.path.join(ROOT, "bench"), LAUNCH + ".c", "-o", LAUNCH], check=True)


def sh(cmd, cwd=None):
    t = time.perf_counter()
    r = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{' '.join(cmd)}\n{r.stdout}{r.stderr}")
    return time.perf_counter() - t


def zero_package(name):
    """a one-file Zero package around bench/NAME/NAME.0 (Zero builds packages, not single files)"""
    d = os.path.join(TMP, "zero-" + name)
    os.makedirs(os.path.join(d, "src"), exist_ok=True)
    open(os.path.join(d, "src", "main.0"), "w").write(open(os.path.join(BENCH, name, name + ".0")).read())
    open(os.path.join(d, "zero.toml"), "w").write(
        f'[package]\nname = "{name}"\nversion = "0.1.0"\nlicense = "MIT"\n\n[targets.cli]\nkind = "exe"\n'
        'main = "src/main.0"\ndefaultTarget = "host"\ndevTarget = "host"\nreleaseProfile = "release-fast"\n\n[deps]\n')
    return d


def builds(name, out):
    """column -> (commands, cwd); Zero's build time includes `zero import` (source to graph store) and starts
    without its cache, like the others"""
    src = os.path.join(BENCH, name, name)
    zd = zero_package(name)
    return {
        "Fledge release": ([[FLEDGE, "build", "--release", src + ".fdg", "-o", out]], None),
        "Fledge fast": ([[FLEDGE, "build", src + ".fdg", "-o", out]], None),
        "Rust": ([["rustc", "-Copt-level=3", "-Ccodegen-units=1", "--edition=2021", src + ".rs", "-o", out]], None),
        "C": ([["clang", "-O3", src + ".c", "-o", out, "-lm"]], None),
        "Zero": ([["rm", "-rf", ".zero", "zero.graph"], [ZERO, "import", "."],
                  [ZERO, "build", "--profile", "release-fast", "--out", out]], zd),
    }


COLS = list(builds("fib", "x"))
res = {"zero": subprocess.run([ZERO, "--version"], capture_output=True, text=True).stdout.strip(),
       "load": [], "runs": RUNS, "date": time.strftime("%Y-%m-%d"), "programs": {}}
for name in PROGRAMS:
    exe, bt = {}, {c: [] for c in COLS}
    for _ in range(RUNS):  # build times, interleaved
        for c in COLS:
            exe[c] = os.path.join(TMP, name + "-" + c.replace(" ", "-"))
            cmds, cwd = builds(name, exe[c])[c]
            bt[c].append(sum(sh(x, cwd) for x in cmds))
    t, kb, outs = {c: [] for c in COLS}, {c: [] for c in COLS}, {}
    for _ in range(RUNS):
        res["load"].append(os.getloadavg()[0])
        for c in COLS:
            r = subprocess.run([LAUNCH, LAUNCH + ".out", exe[c]], capture_output=True, text=True)
            if r.returncode:
                sys.exit(f"{name} {c}: exit {r.returncode}\n{r.stderr}")
            s, m = open(LAUNCH + ".out").read().split()
            t[c].append(float(s)); kb[c].append(int(m)); outs[c] = r.stdout
    if len(set(outs.values())) != 1:
        sys.exit(f"{name}: outputs differ: {outs}")
    res["programs"][name] = {
        "output": outs["C"].strip(),
        "time_s": {c: min(v) for c, v in t.items()},
        "memory_mb": {c: statistics.median(v) / 1024 for c, v in kb.items()},
        "size_kb": {c: os.path.getsize(exe[c]) / 1000 for c in COLS},
        "build_ms": {c: min(v) * 1000 for c, v in bt.items()},
    }
    print(name, json.dumps(res["programs"][name]), file=sys.stderr, flush=True)
json.dump(res, open(os.path.join(HERE, "results.json"), "w"), indent=1)
print(f"load {min(res['load']):.0f}-{max(res['load']):.0f}")
