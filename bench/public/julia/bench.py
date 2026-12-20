"""Local Julia Microbenchmarks adaptations. Keep preparation out of the measured job."""
import argparse
import datetime
import hashlib
import json
import math
import os
from pathlib import Path
import platform
from statistics import median
import subprocess
import sys

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import common

OUT = HERE.parents[2] / "target" / "julia"
FLEDGE = str(Path(os.environ.get("FLEDGE_BIN", OUT / "fledge")).resolve())
RUBY = ["ruby", "--disable-yjit", "--disable-zjit"]
PHP = ["php", "-n", "-d", "opcache.enable_cli=0", "-d", "opcache.jit=off",
       "-d", "opcache.jit_buffer_size=0"]
TASKS = {
    # argument, compiled rounds, interpreted rounds
    "iteration_pi_sum": (10000, 20000, 500),
    "recursion_quicksort": (5000, 1000, 50),
    "recursion_fibonacci": (20, 20000, 500),
}
TABLES = {
    "Compiled": {name: [str(OUT / exe)] for name, exe in
                 [("Fledge release", "fdg"), ("C", "c"), ("Rust", "rust"), ("Go", "go")]},
    "Interpreters": {
        "Fledge interpreter": [FLEDGE, "run", "--interpret", "work.fdg"],
        "CPython": [sys.executable, "-B", "work.py"],
        "Ruby": RUBY + ["work.rb"],
        "PHP": PHP + ["work.php"],
    },
}


def read(cmd):
    return subprocess.check_output(cmd, text=True, timeout=90).strip()


def versions():
    if platform.python_implementation() != "CPython":
        raise RuntimeError("Run with CPython")
    jit = getattr(sys, "_jit", None)
    if jit and jit.is_enabled():
        raise RuntimeError("Set PYTHON_JIT=0")
    read(RUBY + ["-e", "abort if (defined?(RubyVM::YJIT) && RubyVM::YJIT.enabled?) || "
                 "(defined?(RubyVM::ZJIT) && RubyVM::ZJIT.enabled?)"])
    read(PHP + ["-r", "if (ini_get('opcache.enable_cli') || (int)ini_get('opcache.jit_buffer_size')) exit(1);"])
    return [read(cmd).splitlines()[0] for cmd in [
        [FLEDGE, "--version"], ["clang", "--version"], ["rustc", "--version"],
        ["go", "version"], [sys.executable, "--version"], RUBY + ["--version"], PHP + ["--version"]]]


def prepare():
    OUT.mkdir(parents=True, exist_ok=True)
    native = "-mcpu=native" if platform.machine() in ("arm64", "aarch64") else "-march=native"
    launch = OUT / "launch.c"
    launch.write_text(common.LAUNCH_C)
    commands = [
        [FLEDGE, "build", "--release", "--native", "work.fdg", "-o", OUT / "fdg"],
        ["clang", "-O3", native, "-ffp-contract=off", "work.c", "-o", OUT / "c"],
        ["rustc", "-O", "-C", "target-cpu=native", "work.rs", "-o", OUT / "rust"],
        ["go", "build", "-o", OUT / "go", "work.go"],
        ["clang", "-O2", "-I", HERE.parents[1], launch, "-o", OUT / "launch"],
    ]
    for cmd in commands:
        print("+", *cmd, flush=True)
        subprocess.run(cmd, check=True)


def oracle(task, n, rounds):
    if task == "iteration_pi_sum":
        return math.fsum(1.0 / (i * i) for i in range(1, n + 1)) * rounds
    if task == "recursion_fibonacci":
        a, b = 0, 1
        for _ in range(n):
            a, b = b, a + b
        return a * rounds
    # Compute the sorted rank checksum using integers and Python's built-in sort.
    seed, digest = 17, 0
    for _ in range(rounds):
        values = []
        for _ in range(n):
            seed = seed * 48271 % 2147483647
            values.append(seed)
        digest += sum(i * x for i, x in enumerate(sorted(values), 1))
        digest %= 2147483647
    return digest


def verify(name, task, output, expected):
    ok = (math.isclose(float(output), expected, rel_tol=2e-12)
          if task == "iteration_pi_sum" else output == str(expected))
    if not ok:
        raise RuntimeError(f"{name} {task}: {output}, expected {expected}")


def fingerprint():
    files = [Path(FLEDGE), OUT / "launch", *sorted(HERE.glob("work.*")),
             *(Path(cmd[0]) for cmd in TABLES["Compiled"].values())]
    return {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in files}


def smoke():
    for task, (n, _, _) in TASKS.items():
        expected = oracle(task, n, 2)
        for group in TABLES.values():
            for name, cmd in group.items():
                common.native.check_all(cmd)
                verify(name, task, read(cmd + [task, str(n), "2"]), expected)
        print(f"{task} {n} x 2: all eight outputs verified ({expected})")


def measure(repeats, tools):
    load = lambda: [round(x, 2) for x in os.getloadavg()]
    meta = dict(date=datetime.datetime.now().astimezone().isoformat(), system=platform.platform(),
                cpu=platform.machine(), cores=os.cpu_count(), versions=tools, load_start=load(),
                repeats=repeats, inputs=TASKS, results={})
    if platform.system() == "Darwin":
        meta["cpu"] = read(["sysctl", "-n", "machdep.cpu.brand_string"])
    report = ["# Preliminary measurements", "", f"{meta['date']} · {meta['cpu']} · {meta['system']}",
              f"Median of {repeats} process times in milliseconds. One warm-up per cell.",
              "Load averages cover 1, 5 and 15 minutes. Other processes can affect these times.", "",
              *["- " + tool for tool in tools]]
    for size, (table, group) in enumerate(TABLES.items(), 1):
        report += ["", f"## {table}", "", "| Task | Input × rounds | " + " | ".join(group) + " |",
                   "|---|---:|" + "---:|" * len(group)]
        for task, sizes in TASKS.items():
            n, rounds = sizes[0], sizes[size]
            args = [task, n, rounds]
            expected = oracle(*args)
            row = dict(expected=expected, load_start=load(), milliseconds={k: [] for k in group})
            names = list(group)
            for run in range(-1, repeats):
                # Rotate first position. Warm up each command with the actual input.
                order = (run + 1) % len(names)
                for name in names[order:] + names[:order]:
                    sample = common.timed(str(OUT), group[name], args, None)
                    if not sample:
                        raise RuntimeError(f"{name} failed on {args}")
                    elapsed, _, output, _ = sample
                    verify(name, task, output.decode().strip(), expected)
                    if run >= 0:
                        row["milliseconds"][name].append(elapsed * 1000)
            row["load_end"] = load()
            meta["results"].setdefault(table, {})[task] = row
            cells = " | ".join(f"{median(times):.3f}" for times in row["milliseconds"].values())
            report.append(f"| {task} | {n} × {rounds} | {cells} |")
            print(table, report[-1], row["load_start"], row["load_end"], flush=True)
    meta["load_end"] = load()
    report += ["", f"Load averages at start {meta['load_start']}, at end {meta['load_end']}.", ""]
    (OUT / "samples.json").write_text(json.dumps(meta, indent=2) + "\n")
    (OUT / "report.md").write_text("\n".join(report))
    print("\n".join(report))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=["prepare", "measure"])
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()
    if args.repeats < 3:
        parser.error("Use at least three repeats")
    os.chdir(HERE)
    os.environ.update(PYTHON_JIT="0", GOTOOLCHAIN="local", GOPROXY="off")
    for key in ("PYTHONPATH", "RUBYOPT", "RUBY_YJIT_ENABLE", "RUBY_ZJIT_ENABLE", "GOFLAGS"):
        os.environ.pop(key, None)
    tools = versions()
    print(*tools, sep="\n", flush=True)
    seal = OUT / "verified.json"
    if args.phase == "prepare":
        prepare()
        smoke()
        seal.write_text(json.dumps(fingerprint()))
    else:
        if fingerprint() != json.loads(seal.read_text()):
            raise RuntimeError("Sources or executables changed. Run prepare again.")
        measure(args.repeats, tools)


if __name__ == "__main__":
    main()
