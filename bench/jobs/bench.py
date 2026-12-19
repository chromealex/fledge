"""Benchmarks of the shared-memory parts of spec/concurrency.md (job graphs, moves into channels, atomic arrays,
rings) against Rust (rayon, crossbeam) and C++ (a std::thread task graph).

  python3 bench/jobs/bench.py [runs] [--min]

ecs: 200 frames of a graph of 64 systems over 100k entities (16 components of f64; each system changes one and
reads two). move: 400 new arrays of 8 MB from a producer to a consumer over a channel. hist: a histogram of 50M
numbers in 1024 atomic bins from a parallel loop. ring: 40M f32 samples from a producer thread through a ring of
4096 (Fledge: blocks of 256 with ring_write/ring_read; Rust: ArrayQueue, one by one).
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "modules"))
from common import FLEDGE, RUNS, sh, measure, table, tokens, machine

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
WORK = ["ecs", "move", "hist", "ring"]
RUST = {"ecs": ["rayon", "serial_rayon"], "move": ["crossbeam"], "hist": ["rayon"], "ring": ["crossbeam"]}
NAMES = {"rayon": "rust rayon", "serial_rayon": "rust rayon, systems in turn", "crossbeam": "rust crossbeam"}
ONE = "fledge --release, 1 thread"

# build output of Rust goes to the external disk when it is there (owner's instruction)
ext = "/Volumes/KINGSTON/fledge-build"
top = os.path.basename(os.path.realpath(os.path.join(HERE, "..", "..")))
target = os.path.join(ext, top, "benchjobs") if os.path.isdir(ext) else os.path.join(TMP, "rust")
sh(["cargo", "build", "--release", "-q", "--offline", "--target-dir", target], cwd=os.path.join(HERE, "rust"))
cpp = os.path.join(TMP, "ecs_cpp")
sh(["clang++", "-std=c++17", "-O3", "-ffp-contract=off", os.path.join(HERE, "cpp", "ecs.cpp"), "-o", cpp, "-lpthread"])

cols = ["fledge --release", ONE, "fledge", "rust rayon", "rust rayon, systems in turn", "rust crossbeam", "c++ threads"]
times, memory, src_rows = [], [], {}
for w in WORK:
    cmds = {}
    for mode, name in (["--release"], "fledge --release"), ([], "fledge"):
        exe = os.path.join(TMP, w + name.replace(" ", ""))
        sh([FLEDGE, "build", *mode, os.path.join(HERE, w + ".fdg"), "-o", exe])
        cmds[name] = [exe]
    if w != "ring":  # two threads that wait for each other: one thread would never end
        cmds[ONE] = ["env", "FLEDGE_THREADS=1", cmds["fledge --release"][0]]
    for v in RUST[w]:
        cmds[NAMES[v]] = [os.path.join(target, "release", f"{w}_{v}")]
    if w == "ecs":
        cmds["c++ threads"] = [cpp]
    t, mb = measure(cmds)
    times.append((w, t))
    memory.append((w, mb))
    src_rows[w] = {"fledge --release": os.path.join(HERE, w + ".fdg"),
                   **{NAMES[v]: os.path.join(HERE, "rust", "src", "bin", f"{w}_{v}.rs") for v in RUST[w]},
                   **({"c++ threads": os.path.join(HERE, "cpp", "ecs.cpp")} if w == "ecs" else {})}
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## jobs\n\n{machine()}; {RUNS} runs.")
table("Run time, seconds", times, cols, chart="jobs-run-time", unit=" s")
table("Peak memory, MB", memory, cols, "{:.1f}", chart="jobs-memory", unit=" MB")
scols = [c for c in cols if c not in (ONE, "fledge")]
table("Size of the source: tokens", [(w, {c: tokens(p) for c, p in s.items()}) for w, s in src_rows.items()],
      scols, "{:.0f}", chart="jobs-tokens")
shutil.rmtree(TMP, ignore_errors=True)
