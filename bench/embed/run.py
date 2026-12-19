#!/usr/bin/env python3
"""bench/embed: Fledge embedded in a C host (interpreter and machine code) against Lua 5.5 and LuaJIT on typical
game-script work. Builds host.c once per engine, runs each workload in a fresh process (best of N runs), checks
that all engines computed the same, and prints a markdown table of times and one of peak memory.

    python3 bench/embed/run.py [N] [--lib target/release/libfledge.a]

Run it through the slot wrapper: ../job --bench python3 bench/embed/run.py 5
"""
import json, os, subprocess, sys, tempfile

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


def build(tmp, lib):
    cc = os.environ.get("CC", "cc")
    host = os.path.join(HERE, "host.c")
    out = {}
    libs = ["-lm", "-lpthread"] + (["-ldl"] if sys.platform.startswith("linux") else [])
    exe = os.path.join(tmp, "fledge")
    subprocess.run([cc, "-O2", "-DENGINE_FLEDGE", "-I" + os.path.join(ROOT, "include"), host, lib, "-o", exe] + libs, check=True)
    out["Fledge interp"] = [exe]
    out["Fledge JIT"] = [exe, "jit"]
    # both linked statically, as libfledge.a is
    for name, pkg, inc, a in [("Lua 5.5", "lua@5.5", "include/lua5.5", "liblua.a"), ("LuaJIT", "luajit", "include/luajit-2.1", "libluajit-5.1.a")]:
        pre = brew(pkg)
        if not pre or not os.path.isfile(os.path.join(pre, "lib", a)):
            continue
        exe = os.path.join(tmp, a.split(".")[0])
        subprocess.run([cc, "-O2", "-DENGINE_LUA", "-I" + os.path.join(pre, inc), host, os.path.join(pre, "lib", a), "-o", exe] + libs, check=True)
        out[name] = [exe]
    return out


def main():
    args = sys.argv[1:]
    n = int(args[0]) if args and args[0].isdigit() else 3
    lib = os.path.join(ROOT, "target", "release", "libfledge.a")
    if "--lib" in args:
        lib = args[args.index("--lib") + 1]
    with tempfile.TemporaryDirectory() as tmp:
        engines = build(tmp, lib)
        res = {}
        for w, _ in WORK:
            for e, cmd in engines.items():
                if w == "update_view" and not e.startswith("Fledge"):
                    continue
                best = None
                for _ in range(n):
                    r = subprocess.run(cmd[:1] + [HERE, w] + cmd[1:], capture_output=True, text=True)
                    if r.returncode != 0:
                        print(f"{e} {w}: {r.stderr.strip()}", file=sys.stderr)
                        break
                    j = json.loads(r.stdout)
                    t = j["load_ms"] if w == "load" else j["ms"]
                    if best is None or t < best[0]:
                        best = (t, j)
                if best:
                    res[(w, e)] = best
            checks = {res[(w, e)][1]["check"] for e in engines if (w, e) in res}
            if len(checks) > 1:
                print(f"WARNING {w}: engines disagree: {checks}", file=sys.stderr)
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
