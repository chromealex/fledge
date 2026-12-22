#!/usr/bin/env python3
"""bench/embed: Fledge embedded in a C host (interpreter and machine code) against Lua 5.5 and LuaJIT on typical
game-script work. Builds host.c once per engine, runs each workload in a fresh process (best of N runs), checks
that all engines computed the same, and prints a markdown table of times and one of peak memory.

    python3 bench/embed/run.py [N] [--lib LIBRARY]

It measures the libfledge.a that tools/embed_lib.sh makes from target/release/libfledge.a, the one tools/dist.sh
packs for C programs (on macOS its code in the order of tools/fledge.order); --lib measures another.
    python3 bench/embed/run.py 11 --compare target/libfledge-before.a

The comparison alternates the order of the two Fledge builds. It prints medians, for tuning only.

Run it through the slot wrapper: ../job --bench python3 bench/embed/run.py 5
"""
import json, os, statistics, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "bench"))
import marks  # noqa: E402

WORK = [
    ("calls", "script → host, 5M calls (fledge_value host function)"),
    ("c_calls", "script → host, 5M calls (C function: fledge_extern / lua_CFunction)"),
    ("from_host", "host → script, 1M calls"),
    ("update", "10k entities × 100 ticks through host functions"),
    ("update_view", "10k entities × 100 ticks on the host's array in place"),
    ("events", "1M string events (dispatch on the name, some text building)"),
    ("field", "64×64 diffusion field × 200 ticks"),
    ("load", "start and load the script"),
]


def brew(name):
    try:
        return subprocess.run(["brew", "--prefix", name], capture_output=True, text=True, check=True).stdout.strip()
    except Exception:
        return None


def build(tmp, lib, compare=None):
    cc = os.environ.get("CC", "cc")
    host = os.path.join(HERE, "host.c")
    out = {}
    libs = ["-lm", "-lpthread"] + (["-ldl"] if sys.platform.startswith("linux") else [])
    for name, archive in ([("before", compare), ("after", lib)] if compare else [("Fledge", lib)]):
        exe = os.path.join(tmp, name.lower())
        subprocess.run([cc, "-O2", "-DENGINE_FLEDGE", "-I" + os.path.join(ROOT, "include"), host, archive, "-o", exe] + libs, check=True)
        out[name + " interp"] = [exe]
        out[name + " JIT"] = [exe, "jit"]
    if compare:
        return out
    # both linked statically, as libfledge.a is
    for name, pkg, inc, a in [("Lua 5.5", "lua@5.5", "include/lua5.5", "liblua.a"), ("LuaJIT", "luajit", "include/luajit-2.1", "libluajit-5.1.a")]:
        pre = brew(pkg)
        if not pre or not os.path.isfile(os.path.join(pre, "lib", a)):
            continue
        exe = os.path.join(tmp, a.split(".")[0])
        subprocess.run([cc, "-O2", "-DENGINE_LUA", "-I" + os.path.join(pre, inc), host, os.path.join(pre, "lib", a), "-o", exe] + libs, check=True)
        out[name] = [exe]
    return out


def measure(engines, n):
    def run(engine, task):
        cmd = engines[engine]
        r = subprocess.run(cmd[:1] + [HERE, task] + cmd[1:], capture_output=True, text=True, check=True)
        return json.loads(r.stdout)

    # Exclude first launch checks of new binaries, including the Lua hosts.
    for e in engines:
        run(e, "load")
    samples = {}
    for w, _ in WORK:
        check = None
        for i in range(n):
            for e in (reversed(engines) if i % 2 else engines):
                if w == "update_view" and e.startswith("Lua"):
                    continue
                j = run(e, w)
                if check is not None and check != j["check"]:
                    raise ValueError(f"{e} {w} run {i + 1}: got {j['check']}, expected {check}")
                check = j["check"]
                t = j["load_ms"] if w == "load" else j["ms"]
                samples.setdefault((w, e), []).append((t, j))
    return samples


def main():
    args = sys.argv[1:]
    n = int(args[0]) if args and args[0].isdigit() else 3
    if n < 1:
        sys.exit("need at least one run")
    lib = args[args.index("--lib") + 1] if "--lib" in args else None
    compare = args[args.index("--compare") + 1] if "--compare" in args else None
    with tempfile.TemporaryDirectory() as tmp:
        if lib is None:
            lib = os.path.join(tmp, "libfledge.a")
            subprocess.run(["bash", os.path.join(ROOT, "tools", "embed_lib.sh"), lib], check=True)
        engines = build(tmp, lib, compare)
        samples = measure(engines, n)
    if compare:
        print(f"Median of {n} runs per build in ms, alternating order")
        print("task mode before after change")
        for w, _ in WORK:
            for mode in ("interp", "JIT"):
                a, b = [statistics.median(t for t, _ in samples[w, name + " " + mode]) for name in ("before", "after")]
                print(f"{w} {mode} {a:.3f} {b:.3f} {(b / a - 1) * 100:+.1f}%")
        return
    res = {key: min(values, key=lambda x: x[0]) for key, values in samples.items()}
    def table(chart, title, names, cell):
        print(f"<!-- chart: {chart} unit=\"{' ms' if 'memory' not in chart else ' MB'}\" title=\"{title}\" -->")
        print("| workload | " + " | ".join(names) + " |")
        print("|---|" + "---|" * len(names))
        for w, desc in WORK:
            cells = [cell(res[(w, e)]) if (w, e) in res else "–" for e in names]
            print(f"| {desc} | " + " | ".join(marks.mark_row(cells)) + " |")
        print()

    ms = lambda r: f"{r[0]:.1f}"
    # interpreters and compiled code in separate tables (bench/README.md)
    table("embed_interpreters", "Embedded interpreters: game-script work", [e for e in ("Fledge interp", "Lua 5.5") if e in engines], ms)
    table("embed_compiled", "Embedded compiled code: game-script work", [e for e in ("Fledge JIT", "LuaJIT") if e in engines], ms)
    table("embed_memory", "Peak memory of the host process", list(engines), lambda r: f"{r[1]['peak_kb'] / 1024:.1f}")

if __name__ == "__main__":
    main()
