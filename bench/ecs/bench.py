"""ECS benchmark of mutable value structs (spec/values.md): 100k entities with a Transform and a Velocity, each
component an array of structs changed in place (`vel[i].lin.y -= g * dt`), 1000 frames.

Columns: Fledge with `value struct` (stored inline), Fledge with plain `struct` (shared, a heap box per entity),
C (also without fused multiply-add, as Fledge) and Rust (structs by value). Interpreters on 1/10 of the entities and 1/10 of the frames.
Usage: python3 bench/ecs/bench.py [runs] [--min]
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "modules"))
from common import FLEDGE, RUNS, STAT_NAME, sh, measure, table, lines, tokens, machine

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
N, K = 100_000, 1000

exe = {}
for col, src, args in [("fledge --release", "ecs.fdg", ["--release"]), ("fledge", "ecs.fdg", []),
                       ("fledge --release, struct", "ecs_shared.fdg", ["--release"])]:
    exe[col] = os.path.join(TMP, col.replace(" ", "").replace("-", "").replace(",", ""))
    sh([FLEDGE, "build", *args, os.path.join(HERE, src), "-o", exe[col]])
exe["c"] = os.path.join(TMP, "c")
sh(["clang", "-O3", os.path.join(HERE, "ecs.c"), "-o", exe["c"]])
# Fledge does not fuse a * b + c (spec: the same result on every target); clang -O3 does on arm64
exe["c, no fma"] = os.path.join(TMP, "cnofma")
sh(["clang", "-O3", "-ffp-contract=off", os.path.join(HERE, "ecs.c"), "-o", exe["c, no fma"]])
exe["rust"] = os.path.join(TMP, "rust")
sh(["rustc", "-Copt-level=3", "-Ccodegen-units=1", "--edition=2021", os.path.join(HERE, "ecs.rs"), "-o", exe["rust"]])

cols = list(exe)
t, mb = measure({v: [x, str(N), str(K)] for v, x in exe.items()}, tol=1e-9)
print(f"\n## ecs\n\n{machine()}; {STAT_NAME} of {RUNS} runs.")
table("ecs: run time, seconds", [(f"{N // 1000}k entities x {K} frames", t)], cols, chart="ecs-run-time", unit=" s")
table("ecs: peak memory, MB", [("ecs", mb)], cols, "{:.1f}", chart="ecs-memory", unit=" MB")
src = {"fledge --release": "ecs.fdg", "c": "ecs.c", "rust": "ecs.rs"}
table("ecs: size of the source", [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
                                  ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})],
      list(src), "{:.0f}", chart="ecs-source")
# interpreters: the same program on fewer entities and frames, against the compiled run of Fledge
small = [str(N // 10), str(K // 10)]
ti, _ = measure({"fledge run --interpret": [FLEDGE, "run", "--interpret", os.path.join(HERE, "ecs.fdg"), *small],
                 "fledge run --interpret, struct": [FLEDGE, "run", "--interpret", os.path.join(HERE, "ecs_shared.fdg"), *small],
                 "fledge run": [FLEDGE, "run", os.path.join(HERE, "ecs.fdg"), *small]}, tol=1e-9)
table("ecs: interpreter, seconds", [(f"{N // 10000}k entities x {K // 10} frames", ti)], list(ti), chart="ecs-interp", unit=" s")
shutil.rmtree(TMP, ignore_errors=True)
