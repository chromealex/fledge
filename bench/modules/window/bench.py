"""Benchmark of the `window` module: drawing into a 1280 x 720 framebuffer offscreen, in Fledge, C and Rust (the
same drawing rules, plain loops) and Python (Pillow's ImageDraw, if installed).

Workloads, 1000 frames each: `shapes` clears and draws 300 rectangles, 100 lines and 50 filled circles a frame;
`sprites` clears and draws 400 sprites of 32 x 32 with alpha a frame. Fledge, C and Rust print the same checksum
of the last frame; Pillow draws by its own rules and is not compared. Python runs 1/10 of the frames, scaled up.
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
FRAMES = 1000
PY_DIV = 10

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
try:
    import PIL  # noqa: F401
    pillow = True
except ImportError:
    pillow = False

cols = ["fledge --release", "fledge", "fledge run", "c", "rust", "python pillow"]
times, per_frame, memory = [], [], []
for w in ["shapes", "sprites"]:
    cmds = {v: [x, w, str(FRAMES)] for v, x in exe.items()}
    cmds["fledge run"] = [FLEDGE, "run", os.path.join(HERE, "draw.fdg"), w, str(FRAMES)]
    t, mb = measure(cmds)
    if pillow:
        pt, pmb = measure({"python pillow": [sys.executable, os.path.join(HERE, "draw.py"), w, str(FRAMES // PY_DIV)]}, runs=max(1, RUNS // 2))
        t["python pillow"], mb["python pillow"] = pt["python pillow"] * PY_DIV, pmb["python pillow"]
    times.append((f"{w}, {FRAMES} frames", t))
    per_frame.append((w, {v: s / FRAMES * 1000 for v, s in t.items()}))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## window\n\n{machine()}; median of {RUNS} runs. Python ran 1/{PY_DIV} of the frames, scaled up.")
table("window: run time, seconds", times, cols, chart="window-run-time", unit=" s")
table("window: time per frame, ms", per_frame, cols, "{:.2f}", chart="window-per-frame", unit=" ms")
table("window: peak memory, MB", memory, cols, "{:.1f}", chart="window-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("window: size of the program, KB", [("draw", size)], ["fledge --release", "fledge", "c", "rust"], "{:.0f}", chart="window-size", unit=" KB")
src = {"fledge --release": "draw.fdg", "c": "draw.c", "rust": "rust/src/main.rs", "python pillow": "draw.py"}
table("window: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                     ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="window-source")
shutil.rmtree(TMP, ignore_errors=True)
