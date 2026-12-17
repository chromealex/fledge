"""Benchmark of the `image` module: reading, scaling and writing a 4000 x 3000 picture, in Fledge (stb_image,
its own resize, zlib for PNG), C (stb_image and stb_image_write as they come), Rust (the image crate) and Python
(Pillow, if installed). Pixels are RGBA in all.

gen.fdg writes the inputs. Workloads: `png-read`, `jpeg-read`, and three that read the JPEG first: `resize` (to
1000 x 750 and 2000 x 1500, triangle filter), `png-write` and `jpeg-write` (quality 90, to memory).
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine

HERE = os.path.dirname(os.path.abspath(__file__))
VENDOR = os.path.join(HERE, "..", "..", "..", "vendor")
TMP = tempfile.mkdtemp()
DATA = os.path.join(TMP, "data")
os.makedirs(DATA)
sh([FLEDGE, "build", "--release", os.path.join(HERE, "gen.fdg"), "-o", os.path.join(TMP, "gen")])
sh([os.path.join(TMP, "gen"), DATA])

exe = {}
exe["fledge --release"] = os.path.join(TMP, "fr")
sh([FLEDGE, "build", "--release", os.path.join(HERE, "img.fdg"), "-o", exe["fledge --release"]])
exe["fledge"] = os.path.join(TMP, "ff")
sh([FLEDGE, "build", os.path.join(HERE, "img.fdg"), "-o", exe["fledge"]])
exe["c stb"] = os.path.join(TMP, "c")
sh(["cc", "-O3", "-w", "-I", VENDOR, os.path.join(HERE, "img.c"), "-o", exe["c stb"], "-lm"])
target = os.path.join(TMP, "rust")
sh(["cargo", "build", "--release", "-q", "--target-dir", target], cwd=os.path.join(HERE, "rust"))
exe["rust image"] = os.path.join(target, "release", "img")
try:
    import PIL  # noqa: F401
    pillow = True
except ImportError:
    pillow = False

cols = ["fledge --release", "fledge", "fledge run", "c stb", "rust image", "python pillow"]
times, memory = [], []
for w in ["png-read", "jpeg-read", "resize", "png-write", "jpeg-write"]:
    cmds = {v: [x, w, DATA] for v, x in exe.items() if not (v == "c stb" and w == "resize")}
    cmds["fledge run"] = [FLEDGE, "run", os.path.join(HERE, "img.fdg"), w, DATA]
    if pillow:
        cmds["python pillow"] = [sys.executable, os.path.join(HERE, "img.py"), w, DATA]
    t, mb = measure(cmds)
    times.append((w, t))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## image\n\n{machine()}; median of {RUNS} runs.")
table("image: run time, seconds", times, cols, chart="image-run-time", unit=" s")
table("image: peak memory, MB", memory, cols, "{:.0f}", chart="image-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("image: size of the program, KB", [("img", size)], ["fledge --release", "fledge", "c stb", "rust image"], "{:.0f}", chart="image-size", unit=" KB")
src = {"fledge --release": "img.fdg", "c stb": "img.c", "rust image": "rust/src/main.rs", "python pillow": "img.py"}
table("image: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                    ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="image-source")
shutil.rmtree(TMP, ignore_errors=True)
