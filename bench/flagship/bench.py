#!/usr/bin/env python3
"""Measures logscope (bench/flagship) in Fledge and Rust: run time, peak memory, binary size, build times, source size.

  python3 bench/flagship/bench.py [runs] [--skip-build-time] [--skip-run]

Makes bench/flagship/data/full with gen.py if it is missing (about 380 MB, not in git). Every run is checked to
print the same report as the Rust version. Runs of the different versions alternate, so a busy moment of the
machine hits all of them; the tables take the best of `runs` (default 5) for times and the median for memory.
Writes bench/flagship/results.json and prints the tables as Markdown.
"""
import json, os, platform, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
DATA = os.path.join(HERE, "data", "full")
ARGS = ["--since", "2026-03-14T06"]
RUNS = int(next((a for a in sys.argv[1:] if a.isdigit()), "5"))
TMP = tempfile.mkdtemp(prefix="flagship-")
ENV = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"])
for k in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL"):
    ENV.pop(k, None)


def sh(cmd, cwd=None, env=None, check=True):
    r = subprocess.run(cmd, cwd=cwd, env=env or ENV, capture_output=True, text=True)
    if check and r.returncode != 0:
        sys.exit(f"failed: {' '.join(cmd)}\n{r.stdout}\n{r.stderr}")
    return r


def timed(cmd, cwd=None, env=None):
    t = time.perf_counter()
    sh(cmd, cwd, env)
    return time.perf_counter() - t


def run(cmd, env=None):
    """seconds, peak memory in MB, output"""
    t = time.perf_counter()
    r = subprocess.run(["/usr/bin/time", "-l", *cmd], env=env or ENV, capture_output=True, text=True)
    s = time.perf_counter() - t
    if r.returncode != 0:
        sys.exit(f"failed: {' '.join(cmd)}\n{r.stderr[-2000:]}")
    rss = next(int(l.split()[0]) for l in r.stderr.splitlines() if "maximum resident set size" in l)
    return s, rss / 1e6, r.stdout


def load():
    return os.getloadavg()[0]


def builds():
    """the binaries, built in TMP"""
    fr, ff = os.path.join(TMP, "fdg-release"), os.path.join(TMP, "fdg-fast")
    src = os.path.join(HERE, "fdg", "logscope.fdg")
    sh([FLEDGE, "build", "--release", src, "-o", fr])
    sh([FLEDGE, "build", src, "-o", ff])
    rs = os.path.join(TMP, "rs")
    shutil.copytree(os.path.join(HERE, "rs"), rs, ignore=shutil.ignore_patterns("target"))
    sh(["cargo", "build", "--release", "--offline", "-q"], cwd=rs)
    return fr, ff, os.path.join(rs, "target", "release", "logscope"), rs


def run_times(fr, ff, rb):
    one = {"FLEDGE_THREADS": "1", "RAYON_NUM_THREADS": "1"}
    src = os.path.join(HERE, "fdg", "logscope.fdg")
    cfgs = {
        "Fledge release": ([fr, DATA, *ARGS], {}),
        "Fledge release, 1 thread": ([fr, DATA, *ARGS], one),
        "Fledge fast": ([ff, DATA, *ARGS], {}),
        "Rust": ([rb, DATA, *ARGS], {}),
        "Rust, 1 thread": ([rb, DATA, *ARGS], one),
        "Fledge run (JIT)": ([FLEDGE, "run", src, DATA, *ARGS], {}),
        "Fledge interp": ([FLEDGE, "run", "--interpret", src, DATA, *ARGS], {}),
    }
    ref = run([rb, DATA, *ARGS])[2]
    t, m, loads = {}, {}, []
    for _ in range(RUNS):
        for name, (cmd, env) in cfgs.items():
            loads.append(load())
            s, mb, out = run(cmd, dict(ENV, **env))
            if out != ref:
                sys.exit(f"{name}: the report differs from the one of Rust")
            t.setdefault(name, []).append(s)
            m.setdefault(name, []).append(mb)
    return {"time_s": {k: min(v) for k, v in t.items()}, "memory_mb": {k: statistics.median(v) for k, v in m.items()},
            "all_times": t, "load": [min(loads), max(loads)], "report_lines": ref.count("\n")}


def edit(path, n):
    """change one function: the text of the error in parse_ts"""
    s = open(path).read()
    i = s.index("bad time")
    j = s.index(":", i)
    open(path, "w").write(s[:i] + f"bad time {n}" + s[j:])


def build_times(rs):
    fd = os.path.join(TMP, "fdg")
    os.makedirs(fd, exist_ok=True)
    fsrc = os.path.join(fd, "logscope.fdg")
    shutil.copy(os.path.join(HERE, "fdg", "logscope.fdg"), fsrc)
    rsrc = os.path.join(rs, "src", "main.rs")
    out = os.path.join(TMP, "x")
    cargo = ["cargo", "build", "--offline", "-q"]
    rows = {}
    loads = []

    def add(row, col, v):
        rows.setdefault(row, {}).setdefault(col, []).append(v)

    sh(cargo, cwd=rs)  # debug deps once
    for n in range(RUNS):
        loads.append(load())
        edit(fsrc, n)
        edit(rsrc, n)
        add("check only", "Fledge", timed([FLEDGE, "check", fsrc]))
        add("check only", "Rust", timed(["cargo", "check", "--offline", "-q"], cwd=rs))
        # fast or debug build, the program itself (Rust: dependencies already built)
        cache = os.path.join(TMP, f"cache{n}")
        add("fast / debug build, clean", "Fledge", timed([FLEDGE, "build", fsrc, "-o", out]))
        sh(["cargo", "clean", "-q", "-p", "logscope"], cwd=rs)
        add("fast / debug build, clean", "Rust", timed(cargo, cwd=rs))
        edit(fsrc, n + 100)
        edit(rsrc, n + 100)
        add("fast / debug build after a change of one function", "Fledge", timed([FLEDGE, "build", fsrc, "-o", out]))
        add("fast / debug build after a change of one function", "Rust", timed(cargo, cwd=rs))
        # release: Fledge with an empty cache, Rust from nothing (dependencies too) and with built dependencies
        env = dict(ENV, FLEDGE_CACHE=cache)
        add("release build, clean", "Fledge", timed([FLEDGE, "build", "--release", fsrc, "-o", out], env=env))
        shutil.rmtree(os.path.join(rs, "target", "release"), ignore_errors=True)
        add("release build, clean", "Rust", timed([*cargo, "--release"], cwd=rs))
        sh(["cargo", "clean", "-q", "--release", "-p", "logscope"], cwd=rs)
        add("release build, clean, dependencies already built", "Fledge", rows["release build, clean"]["Fledge"][-1])
        add("release build, clean, dependencies already built", "Rust", timed([*cargo, "--release"], cwd=rs))
        edit(fsrc, n + 200)
        edit(rsrc, n + 200)
        add("release build after a change of one function", "Fledge", timed([FLEDGE, "build", "--release", fsrc, "-o", out], env=env))
        add("release build after a change of one function", "Rust", timed([*cargo, "--release"], cwd=rs))
        shutil.rmtree(cache, ignore_errors=True)
    return {"build_s": {r: {c: min(v) for c, v in cols.items()} for r, cols in rows.items()}, "load": [min(loads), max(loads)]}


def sizes(fr, ff, rb):
    out = {}
    for name, p in (("Fledge release", fr), ("Fledge fast", ff), ("Rust", rb)):
        s = os.path.join(TMP, "stripped")
        shutil.copy(p, s)
        sh(["strip", s])
        out[name] = {"as built": os.path.getsize(p), "stripped": os.path.getsize(s)}
    return out


def source():
    files = {"Fledge": [os.path.join(HERE, "fdg", "logscope.fdg")],
             "Rust": [os.path.join(HERE, "rs", "src", "main.rs"), os.path.join(HERE, "rs", "Cargo.toml")]}
    out = {}
    for lang, fs in files.items():
        r = sh(["node", os.path.join(ROOT, "bench", "tokens.cjs"), *fs])
        tok = sum(int(l.split()[1]) for l in r.stdout.splitlines())
        lines = sum(int(l.split()[2]) for l in r.stdout.splitlines())
        out[lang] = {"tokens": tok, "lines": lines, "lines_raw": sum(len(open(f).read().splitlines()) for f in fs)}
    return out


def main():
    if not os.path.exists(os.path.join(DATA, "access.jsonl")):
        sh([sys.executable, os.path.join(HERE, "gen.py"), DATA])
    res = {"machine": f"{platform.machine()} {platform.system()} {platform.mac_ver()[0]}", "date": time.strftime("%Y-%m-%d"),
           "runs": RUNS, "rustc": sh(["rustc", "--version"]).stdout.strip()}
    fr, ff, rb, rs = builds()
    res["source"] = source()
    res["size"] = sizes(fr, ff, rb)
    if "--skip-run" not in sys.argv:
        res["run"] = run_times(fr, ff, rb)
    if "--skip-build-time" not in sys.argv:
        res["build"] = build_times(rs)
    json.dump(res, open(os.path.join(HERE, "results.json"), "w"), indent=1)
    print(json.dumps({k: v for k, v in res.items() if k not in ("run",)}, indent=1))
    if "run" in res:
        r = res["run"]
        print("\n| | time, s | peak memory, MB |\n|---|---:|---:|")
        for k in r["time_s"]:
            print(f"| {k} | {r['time_s'][k]:.3g} | {r['memory_mb'][k]:.0f} |")
        print("load", r["load"])
    shutil.rmtree(TMP, ignore_errors=True)


main()
