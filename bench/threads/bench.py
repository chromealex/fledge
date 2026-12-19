"""Benchmarks of spec/concurrency.md: parallel loops, parallel { }, spawn and channels, against Rust (rayon,
std::thread, std mpsc, crossbeam) and Go when it is installed.

  python3 bench/threads/bench.py [runs] [--rust-only]

psum: sum of Collatz steps of 1..20M (a parallel loop with a sum, uneven items). pmap: 100M slots of
floor(sqrt(i)), then their sum (bound by memory). pipe: producer, 4 workers, collector over channels of 1024,
2M messages. ptree: 10 binary trees of depth 20 built and counted with parallel { } / rayon::join.
--rust-only runs only the other languages (before Fledge has `parallel` and `spawn`).
--tokens prints only the size of the sources (o200k_base, bench/tokens.cjs) and runs nothing.
"""
import os, shutil, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "modules"))
from common import FLEDGE, RUNS, sh, measure, table, machine

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
RUST_ONLY = "--rust-only" in sys.argv
WORK = ["psum", "pmap", "pipe", "ptree"]
RUST = {"psum": ["rayon", "std"], "pmap": ["rayon", "std"], "pipe": ["mpsc", "crossbeam"], "ptree": ["rayon", "std"]}
NAMES = {"rayon": "rust rayon", "std": "rust std::thread", "mpsc": "rust std mpsc", "crossbeam": "rust crossbeam"}
ONE = "fledge --release, 1 thread"


def sources():
    """the size of the sources: no program runs for it"""
    rows = []
    for w in WORK:
        files = {"fledge --release": os.path.join(HERE, w + ".fdg"),
                 **{NAMES[v]: os.path.join(HERE, "rust", "src", "bin", f"{w}_{v}.rs") for v in RUST[w]}}
        out = sh(["node", os.path.join(HERE, "..", "tokens.cjs"), *files.values()]).splitlines()
        rows.append((w, {c: int(l.split()[-2]) for c, l in zip(files, out)}))
    cols = ["fledge --release", *NAMES.values()]
    table("Size of the source: tokens (o200k_base)", rows, cols[1:] if RUST_ONLY else cols, "{:.0f}", chart="threads-tokens")


if "--tokens" in sys.argv:
    sources()
    sys.exit()

target = os.path.join(TMP, "rust")
sh(["cargo", "build", "--release", "-q", "--target-dir", target], cwd=os.path.join(HERE, "rust"))
go = shutil.which("go")

cols = ([] if RUST_ONLY else ["fledge --release", ONE, "fledge"]) + \
       ["rust rayon", "rust rayon, 1 thread", "rust std::thread", "rust std mpsc", "rust crossbeam"] + (["go"] if go else [])
times, memory = [], []
for w in WORK:
    cmds, env1 = {}, {}
    if not RUST_ONLY:
        for mode, name in (["--release"], "fledge --release"), ([], "fledge"):
            exe = os.path.join(TMP, w + name.replace(" ", ""))
            sh([FLEDGE, "build", *mode, os.path.join(HERE, w + ".fdg"), "-o", exe])
            cmds[name] = [exe]
        cmds[ONE] = ["env", "FLEDGE_THREADS=1", cmds["fledge --release"][0]]
    for v in RUST[w]:
        cmds[NAMES[v]] = [os.path.join(target, "release", f"{w}_{v}")]
    if "rayon" in RUST[w]:
        cmds["rust rayon, 1 thread"] = ["env", "RAYON_NUM_THREADS=1", os.path.join(target, "release", f"{w}_rayon")]
    if go and os.path.exists(os.path.join(HERE, "go", w + ".go")):
        exe = os.path.join(TMP, w + "go")
        sh(["go", "build", "-o", exe, os.path.join(HERE, "go", w + ".go")])
        cmds["go"] = [exe]
    t, mb = measure(cmds)
    times.append((w, t))
    memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## threads\n\n{machine()}; median of {RUNS} runs.")
table("Run time, seconds", times, cols, chart="threads-run-time", unit=" s")
table("Peak memory, MB", memory, cols, "{:.1f}", chart="threads-memory", unit=" MB")
sources()
shutil.rmtree(TMP, ignore_errors=True)
