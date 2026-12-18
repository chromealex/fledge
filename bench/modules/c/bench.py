"""Benchmark of the `c` module: how much a call of a trivial C function costs, from Fledge, C and Rust, and from
languages run from source through their FFI: Python ctypes, PHP FFI, bun:ffi, Ruby Fiddle, the LuaJIT FFI.

Workloads: `add` calls int64_t add(int64_t, int64_t) N times; `text` passes a 13-byte text N times to a C function
that counts its bytes. Fledge copies the text (it needs a zero byte at the end); C passes its pointer; Rust makes
a CString per call; Python passes bytes through ctypes. add.c is compiled on its own, so nothing is inlined.
Node.js and Lua 5.4 have no FFI of their own. The versions run from source make fewer calls (N_I); their time per
call is that of N_I calls less that of none (start-up and compiling).
"""
import os, platform, shutil, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from common import FLEDGE, RUNS, sh, measure, table, lines, tokens, machine
from interpreters import LANGS, versions

INTERP = [c for c, _, _ in LANGS]

HERE = os.path.dirname(os.path.abspath(__file__))
TMP = tempfile.mkdtemp()
N = {"add": 300_000_000, "text": 50_000_000}
N_I = {"add": 10_000_000, "text": 5_000_000}  # calls from source: about 100 times slower

exe = {}
exe["fledge --release"] = os.path.join(TMP, "fr")
sh([FLEDGE, "build", "--release", os.path.join(HERE, "calls.fdg"), "-o", exe["fledge --release"]])
exe["fledge"] = os.path.join(TMP, "ff")
sh([FLEDGE, "build", os.path.join(HERE, "calls.fdg"), "-o", exe["fledge"]])
exe["c"] = os.path.join(TMP, "c")
sh(["cc", "-O3", "-c", os.path.join(HERE, "add.c"), "-o", os.path.join(TMP, "add.o")])
sh(["cc", "-O3", os.path.join(HERE, "calls.c"), os.path.join(TMP, "add.o"), "-o", exe["c"]])
target = os.path.join(TMP, "rust")
sh(["cargo", "build", "--release", "-q", "--target-dir", target], cwd=os.path.join(HERE, "rust"))
exe["rust"] = os.path.join(target, "release", "calls")
so = os.path.join(TMP, "libadd." + ("dylib" if platform.system() == "Darwin" else "so"))
sh(["cc", "-O3", "-shared", "-fPIC", os.path.join(HERE, "add.c"), "-o", so])

cols = ["fledge --release", "fledge", "c", "rust"]
times, per_call, memory, i_per_call, i_memory = [], [], [], [], []
for w, n in N.items():
    t, mb = measure({v: [x, w, str(n)] for v, x in exe.items()})
    times.append((f"{w}, {n // 1_000_000}M calls", t))
    per_call.append((w, {v: s / n * 1e9 for v, s in t.items()}))
    memory.append((w, mb))
    def calls(k):  # Fledge links add.c itself; the others load the library so; Node.js and Lua have no FFI
        return {v: c + ([] if v.startswith("fledge") else [so]) + [w, str(k)]
                for v, c in versions(HERE, "calls").items() if v not in ("node", "lua")}
    t, mb = measure(calls(N_I[w]))
    t0, _ = measure(calls(0))
    i_per_call.append((w, {v: (s - t0[v]) / N_I[w] * 1e9 for v, s in t.items()}))
    i_memory.append((w, mb))
    print(f"{w}: done", file=sys.stderr, flush=True)

print(f"\n## c\n\n{machine()}; median of {RUNS} runs.")
table("c, compiled: run time, seconds", times, cols, chart="c-run-time", unit=" s")
table("c, compiled: time per call, nanoseconds (the loop included)", per_call, cols, "{:.2f}", chart="c-per-call", unit=" ns")
table("c, compiled: peak memory, MB", memory, cols, "{:.1f}", chart="c-memory", unit=" MB")
table(f"c, interpreters: time per call, nanoseconds ({N_I['add'] // 1_000_000}M and {N_I['text'] // 1_000_000}M calls, less start-up)",
      i_per_call, INTERP, "{:.1f}", chart="c-interp-per-call", unit=" ns")
table("c, interpreters: peak memory, MB", i_memory, INTERP, "{:.1f}", chart="c-interp-memory", unit=" MB")
size = {v: os.path.getsize(x) / 1024 for v, x in exe.items()}
table("c, compiled: size of the program, KB", [("calls", size)], ["fledge --release", "fledge", "c", "rust"], "{:.0f}", chart="c-size", unit=" KB")
for name, src in ("", {"fledge": "calls.fdg", "c": "calls.c", "rust": "rust/src/main.rs"}), \
                 ("-interp", {"fledge": "calls.fdg", "python": "calls.py", "php": "calls.php", "bun": "calls.js", "ruby": "calls.rb", "luajit": "calls.lua"}):
    table(f"c, {'interpreters' if name else 'compiled'}: size of the source, lines / tokens",
          [("lines", {v: lines(os.path.join(HERE, f)) for v, f in src.items()}),
           ("tokens", {v: tokens(os.path.join(HERE, f)) for v, f in src.items()})], list(src), "{:.0f}", chart=f"c-source{name}")
shutil.rmtree(TMP, ignore_errors=True)
