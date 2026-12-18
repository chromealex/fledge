"""Benchmark of the `vector` module: vector and matrix math.

Compiled, all in f32 (vec3 and mat4 of Fledge have f32 components): Fledge, C (structs of float by value,
-ffp-contract=off as Fledge), Rust (glam Vec3, Mat4, Quat). The sums at the end are f64 everywhere. On macOS
clang and rustc join sin and cos of the angle into one sincos call, whose last bit can differ from sinf and cosf,
which Fledge calls in every mode; so `transform` may differ in the last digits, and outputs are compared with a
relative tolerance of 1e-6. Interpreters (bench/modules/interpreters.py): Fledge's interpreter and JIT (f32), Python, PHP,
Node.js, Bun, Lua, LuaJIT and Ruby (f64, a small vector class each), on 1/5 of the points and 1/5 of the steps
or frames; their output is checked with a relative tolerance of 1e-5.
Workloads: `particles` moves 200k particles 100 steps (add, scale, normalize, dot, a bounce); `transform` builds model, view and projection matrices each frame and projects 1M points, 100
frames.
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, STAT_NAME, sh, measure, table, lines, tokens, machine
from interpreters import interpreter_tables

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
WORK = {"particles": (200_000, 100), "transform": (1_000_000, 100)}

exe = {}
exe["fledge --release"] = os.path.join(TMP, "fr")
sh([FLEDGE, "build", "--release", os.path.join(HERE, "vec.fdg"), "-o", exe["fledge --release"]])
exe["fledge"] = os.path.join(TMP, "ff")
sh([FLEDGE, "build", os.path.join(HERE, "vec.fdg"), "-o", exe["fledge"]])
exe["c"] = os.path.join(TMP, "c")
sh(["cc", "-O3", "-ffp-contract=off", os.path.join(HERE, "vec.c"), "-o", exe["c"], "-lm"])
target = os.path.join(TMP, "rust")
sh(["cargo", "build", "--release", "-q", "--target-dir", target], cwd=os.path.join(HERE, "rust"))
exe["rust glam"] = os.path.join(target, "release", "vec")

cols = list(exe)
times, memory = [], []
for w, (n, k) in WORK.items():
    t, mb = measure({v: [x, w, str(n), str(k)] for v, x in exe.items()}, tol=1e-6)
    times.append((f"{w}, {n // 1000}k x {k}", t))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## vector\n\n{machine()}; {STAT_NAME} of {RUNS} runs.")
table("vector: run time, seconds", times, cols, chart="vector-run-time", unit=" s")
table("vector: peak memory, MB", memory, cols, "{:.1f}", chart="vector-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("vector: size of the program, KB", [("vec", size)], cols, "{:.0f}", chart="vector-size", unit=" KB")
src = {"fledge --release": "vec.fdg", "c": "vec.c", "rust glam": "rust/src/main.rs"}
table("vector: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                     ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="vector-source")
interpreter_tables("vector", HERE, "vec", [(f"{w}, {n // 5000}k x {k // 5}", [w, str(n // 5), str(k // 5)]) for w, (n, k) in WORK.items()], tol=1e-5)
shutil.rmtree(TMP, ignore_errors=True)
