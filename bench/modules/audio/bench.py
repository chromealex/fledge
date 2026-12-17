"""Benchmark of the `audio` module: making and mixing samples.

Compiled: Fledge, C and Rust (plain loops over f32). Interpreters (bench/modules/interpreters.py): Fledge's
interpreter and JIT, Python (numpy), Node.js and Bun (Float32Array), PHP, Lua, LuaJIT and Ruby (plain arrays of
doubles), on 1/10 of `tones` and 1/40 of `mix`.
Workloads: `tones` makes 1000 one-second tones of four shapes and adds up their samples; `mix` places 48000
one-second tones into a 60-second stereo track at 44.1 kHz, then halves it. Versions with f32 samples print the
same totals; doubles and numpy's sin and sums round differently, so those are not compared.
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine
from interpreters import interpreter_tables

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
WORK = {"tones": 1000, "mix": 48000}
DIV = {"tones": 10, "mix": 40}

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

cols = list(exe)
times, memory = [], []
for w, n in WORK.items():
    t, mb = measure({v: [x, w, str(n)] for v, x in exe.items()})
    times.append((f"{w}, {n}", t))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## audio\n\n{machine()}; median of {RUNS} runs.")
table("audio: run time, seconds", times, cols, chart="audio-run-time", unit=" s")
table("audio: peak memory, MB", memory, cols, "{:.1f}", chart="audio-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("audio: size of the program, KB", [("snd", size)], cols, "{:.0f}", chart="audio-size", unit=" KB")
src = {"fledge --release": "snd.fdg", "c": "snd.c", "rust": "rust/src/main.rs"}
table("audio: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                    ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="audio-source")
interpreter_tables("audio", HERE, "snd", [(f"{w}, {n // DIV[w]}", [w, str(n // DIV[w])]) for w, n in WORK.items()],
                   same={"fledge interp", "fledge run", "node", "bun"})
shutil.rmtree(TMP, ignore_errors=True)
