"""Benchmark of the `c` module: how much a call of a trivial C function costs, from Fledge, C, Rust and Python.

Workloads: `add` calls int64_t add(int64_t, int64_t) N times; `text` passes a 13-byte text N times to a C function
that counts its bytes. Fledge copies the text (it needs a zero byte at the end); C passes its pointer; Rust makes
a CString per call; Python passes bytes through ctypes. add.c is compiled on its own, so nothing is inlined.
"""
import os, platform, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
N = {"add": 300_000_000, "text": 50_000_000}
PY_N = {"add": 3_000_000, "text": 1_000_000}  # Python is about 100 times slower; its time is scaled up to N

exe = {}
exe["fledge --release"] = os.path.join(TMP, "fr")
sh([FLEDGE, "build", "--release", os.path.join(HERE, "calls.fdg"), "-o", exe["fledge --release"]])
exe["fledge"] = os.path.join(TMP, "ff")
sh([FLEDGE, "build", os.path.join(HERE, "calls.fdg"), "-o", exe["fledge"]])
exe["c"] = os.path.join(TMP, "c")
sh(["cc", "-O3", "-c", os.path.join(HERE, "add.c"), "-o", os.path.join(TMP, "add.o")])
sh(["cc", "-O3", os.path.join(HERE, "calls.c"), os.path.join(TMP, "add.o"), "-o", exe["c"]])
target = os.path.join(TMP, "rust")
sh(["cargo", "build", "--release", "-q", "--target-dir", target], cwd=os.path.join(HERE, "rust"))
exe["rust"] = os.path.join(target, "release", "calls")
so = os.path.join(TMP, "libadd." + ("dylib" if platform.system() == "Darwin" else "so"))
sh(["cc", "-O3", "-shared", "-fPIC", os.path.join(HERE, "add.c"), "-o", so])

cols = ["fledge --release", "fledge", "fledge run", "c", "rust", "python"]
times, per_call, memory = [], [], []
for w, n in N.items():
    cmds = {v: [x, w, str(n)] for v, x in exe.items()}
    cmds["fledge run"] = [FLEDGE, "run", os.path.join(HERE, "calls.fdg"), w, str(n)]
    t, mb = measure(cmds)
    pt, pmb = measure({"python": [sys.executable, os.path.join(HERE, "calls.py"), so, w, str(PY_N[w])]}, runs=max(1, RUNS // 2))
    t["python"], mb["python"] = pt["python"] * n / PY_N[w], pmb["python"]
    times.append((f"{w}, {n // 1_000_000}M calls", t))
    per_call.append((w, {v: s / n * 1e9 for v, s in t.items()}))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## c\n\n{machine()}; median of {RUNS} runs. Python ran {PY_N['add'] // 1_000_000}M and {PY_N['text'] // 1_000_000}M calls, scaled up.")
table("Run time, seconds", times, cols, chart="c-run-time", unit=" s")
table("Time per call, nanoseconds (the loop included)", per_call, cols, "{:.2f}", chart="c-per-call", unit=" ns")
table("Peak memory, MB", memory, cols, "{:.1f}", chart="c-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("Size of the program, KB", [("calls", size)], ["fledge --release", "fledge", "c", "rust"], "{:.0f}", chart="c-size", unit=" KB")
src = {"fledge --release": "calls.fdg", "c": "calls.c", "rust": "rust/src/main.rs", "python": "calls.py"}
table("Size of the source: lines / tokens", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                             ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="c-source")
shutil.rmtree(TMP, ignore_errors=True)
