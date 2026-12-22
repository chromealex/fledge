"""Benchmark of the `image` module: reading, scaling and writing a 4000 x 3000 picture.

Compiled: Fledge (stb_image, its own resize and PNG encoder), C (stb_image and stb_image_write as they come), Rust
(the image crate). Interpreters (bench/modules/interpreters.py): Fledge's interpreter and JIT, Python (Pillow) and
PHP (GD); Node.js, Lua and Ruby have no image library of their own. Pixels are RGBA, in GD truecolor.

gen.fdg writes the inputs. Workloads: `png-read`, `jpeg-read`, and three that read the JPEG first: `resize` (to
1000 x 750 and 2000 x 1500, triangle filter), `png-write` and `jpeg-write` (quality 91, 4:4:4, to memory), and
`png-small`: the smallest PNG file of each, RGB (Fledge encode_small, Pillow optimize=True, the image crate's Best
with adaptive filters, stb and GD at zlib level 9); it prints the size, so that only Fledge's builds must agree.
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine
from interpreters import interpreter_tables, versions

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
cols = list(exe)
WORK = ["png-read", "jpeg-read", "resize", "png-write", "jpeg-write", "png-small"]
FLEDGES = ["fledge --release", "fledge", "fledge interp", "fledge run"]  # png-small prints a size of its own each
times, memory = [], []
for w in WORK:
    cmds = {v: [x, w, DATA] for v, x in exe.items() if not (v == "c stb" and w == "resize")}
    t, mb = measure(cmds, same=FLEDGES if w == "png-small" else None)
    times.append((w, t))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## image\n\n{machine()}; median of {RUNS} runs.")
table("image: run time, seconds", times, cols, chart="image-run-time", unit=" s")
table("image: peak memory, MB", memory, cols, "{:.0f}", chart="image-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("image: size of the program, KB", [("img", size)], cols, "{:.0f}", chart="image-size", unit=" KB")
src = {"fledge --release": "img.fdg", "c stb": "img.c", "rust image": "rust/src/main.rs"}
table("image: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                    ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="image-source")
small = {v: int(sh([x, "png-small", DATA])) / 1e6 for v, x in exe.items()}
small.update({v: int(sh(c + ["png-small", DATA])) / 1e6 for v, c in versions(HERE, "img").items() if v not in FLEDGES})
table("image: the smallest PNG file of the picture, MB (png-small)", [("png-small", small)],
      [*cols, *(v for v in small if v not in cols)], "{:.2f}", chart="image-png-small", unit=" MB")
interpreter_tables("image", HERE, "img", [(w, [w, DATA], FLEDGES if w == "png-small" else None) for w in WORK])
shutil.rmtree(TMP, ignore_errors=True)
