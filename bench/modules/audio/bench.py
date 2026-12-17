"""Benchmark of the `audio` module: making and mixing samples, in Fledge, C and Rust (plain loops over f32) and
Python (numpy, if installed).

Workloads: `tones` makes 1000 one-second tones of four shapes and adds up their samples; `mix` places 48000
one-second tones into a 60-second stereo track at 44.1 kHz, then halves it. Fledge, C and Rust print the same
totals; numpy's sin and sums round differently, so Python's are not compared. Python runs 1/10 of `mix`, scaled.
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
WORK = {"tones": 1000, "mix": 48000}
PY_DIV = {"tones": 1, "mix": 10}

exe = {}
exe["fledge --release"] = os.path.join(TMP, "fr")
sh([FLEDGE, "build", "--release", os.path.join(HERE, "snd.fdg"), "-o", exe["fledge --release"]])
exe["fledge"] = os.path.join(TMP, "ff")
sh([FLEDGE, "build", os.path.join(HERE, "snd.fdg"), "-o", exe["fledge"]])
exe["c"] = os.path.join(TMP, "c")
sh(["cc", "-O3", "-ffp-contract=off", os.path.join(HERE, "snd.c"), "-o", exe["c"], "-lm"])
target = os.path.join(TMP, "rust")
sh(["cargo", "build", "--release", "-q", "--target-dir", target], cwd=os.path.join(HERE, "rust"))
exe["rust"] = os.path.join(target, "release", "snd")
try:
    import numpy  # noqa: F401
    have_numpy = True
except ImportError:
    have_numpy = False

cols = ["fledge --release", "fledge", "fledge run", "c", "rust", "python numpy"]
times, memory = [], []
for w, n in WORK.items():
    cmds = {v: [x, w, str(n)] for v, x in exe.items()}
    cmds["fledge run"] = [FLEDGE, "run", os.path.join(HERE, "snd.fdg"), w, str(n)]
    t, mb = measure(cmds)
    if have_numpy:
        pt, pmb = measure({"python numpy": [sys.executable, os.path.join(HERE, "snd.py"), w, str(n // PY_DIV[w])]}, runs=max(1, RUNS // 2))
        t["python numpy"], mb["python numpy"] = pt["python numpy"] * PY_DIV[w], pmb["python numpy"]
    times.append((f"{w}, {n}", t))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## audio\n\n{machine()}; median of {RUNS} runs. Python ran 1/{PY_DIV['mix']} of `mix`, scaled up.")
table("audio: run time, seconds", times, cols, chart="audio-run-time", unit=" s")
table("audio: peak memory, MB", memory, cols, "{:.1f}", chart="audio-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("audio: size of the program, KB", [("snd", size)], ["fledge --release", "fledge", "c", "rust"], "{:.0f}", chart="audio-size", unit=" KB")
src = {"fledge --release": "snd.fdg", "c": "snd.c", "rust": "rust/src/main.rs", "python numpy": "snd.py"}
table("audio: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                    ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="audio-source")
shutil.rmtree(TMP, ignore_errors=True)
