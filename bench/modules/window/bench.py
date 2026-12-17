"""Benchmark of the `window` module: drawing into a 1280 x 720 framebuffer offscreen.

Compiled: Fledge, C and Rust (the same drawing rules, plain loops). Interpreters (bench/modules/interpreters.py):
Fledge's interpreter and JIT, Node.js, Bun, Lua, LuaJIT and Ruby (the same rules, plain loops), Python (Pillow's
ImageDraw) and PHP (GD), on 20 frames. Pillow and GD draw by their own rules, so their checksums differ.

Workloads, 1000 frames each: `shapes` clears and draws 300 rectangles, 100 lines and 50 filled circles a frame;
`sprites` clears and draws 400 sprites of 32 x 32 with alpha a frame. All but Pillow and GD print the same
checksum of the last frame.
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine
from interpreters import interpreter_tables

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
FRAMES = 1000

exe = {}
exe["fledge --release"] = os.path.join(TMP, "fr")
sh([FLEDGE, "build", "--release", os.path.join(HERE, "draw.fdg"), "-o", exe["fledge --release"]])
exe["fledge"] = os.path.join(TMP, "ff")
sh([FLEDGE, "build", os.path.join(HERE, "draw.fdg"), "-o", exe["fledge"]])
exe["c"] = os.path.join(TMP, "c")
sh(["cc", "-O3", os.path.join(HERE, "draw.c"), "-o", exe["c"]])
target = os.path.join(TMP, "rust")
sh(["cargo", "build", "--release", "-q", "--target-dir", target], cwd=os.path.join(HERE, "rust"))
exe["rust"] = os.path.join(target, "release", "draw")
cols = list(exe)
times, per_frame, memory = [], [], []
for w in ["shapes", "sprites"]:
    t, mb = measure({v: [x, w, str(FRAMES)] for v, x in exe.items()})
    times.append((f"{w}, {FRAMES} frames", t))
    per_frame.append((w, {v: s / FRAMES * 1000 for v, s in t.items()}))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## window\n\n{machine()}; median of {RUNS} runs.")
table("window: run time, seconds", times, cols, chart="window-run-time", unit=" s")
table("window: time per frame, ms", per_frame, cols, "{:.2f}", chart="window-per-frame", unit=" ms")
table("window: peak memory, MB", memory, cols, "{:.1f}", chart="window-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("window: size of the program, KB", [("draw", size)], cols, "{:.0f}", chart="window-size", unit=" KB")
src = {"fledge --release": "draw.fdg", "c": "draw.c", "rust": "rust/src/main.rs"}
table("window: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                     ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="window-source")
interpreter_tables("window", HERE, "draw", [(f"{w}, 20 frames", [w, "20"]) for w in ["shapes", "sprites"]],
                   same={"fledge interp", "fledge run", "node", "bun", "lua", "luajit", "ruby"})
shutil.rmtree(TMP, ignore_errors=True)
