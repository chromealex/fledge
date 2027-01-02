#!/usr/bin/env python3
"""Makes bench/windows/README.md from the outputs of the harnesses in raw/: tables.py > README.md

One table per question, all languages side by side. Every difference counts, there are no ties. The memory of Fledge is
that with one thread, as the other programs use one too."""
import json, os, re, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from marks import mark_row, plain  # noqa: E402

ONE = "fledge --release, 1 thread"
NAMES = {"fledge --release": "Fledge release", ONE: "Fledge release, 1 thread", "fledge": "Fledge fast", "rust": "Rust", "c": "C", "c++": "C++"}


def read(path):
    out, title = {}, None
    for l in open(path, encoding="utf-8"):
        c = [plain(x) for x in l.strip().strip("|").split("|")]
        if l.startswith("### "):
            title = l[4:].split(",")[0].split(" (")[0].strip()
            if title.startswith("Other languages: build"):
                title = "langs build"
            elif title.startswith("Other languages: "):
                title = "langs " + title[17:]
            cols = None
        elif title and l.startswith("|") and not l.startswith("|---"):
            if cols is None:
                cols = c[1:]
            else:
                out.setdefault(title, {})[c[0]] = {k: v for k, v in zip(cols, c[1:]) if v != "–"}
    return out


def table(title, rows, cols, note=""):
    print(f"\n## {title}\n" + (f"\n{note}\n" if note else ""))
    print("| | " + " | ".join(NAMES.get(c, c) for c in cols) + " |\n|---|" + "---:|" * len(cols))
    for r, v in rows.items():
        print(f"| {r} | " + " | ".join(mark_row([f"{float(v[c]):g}" if c in v else "–" for c in cols], tol=0)) + " |")


def both(a, b):
    return {r: {**a[r], **b.get(r, {})} for r in a}


RAW = os.path.join(os.path.dirname(os.path.abspath(__file__)), "raw")
core, scr = read(os.path.join(RAW, "core.txt")), read(os.path.join(RAW, "scripting.txt"))
langs = ["C#", "C# AOT", "Java", "Kotlin", "Go", "Swift", "Zig", "Zig fast"]
own = ["rust", "c", "c++"]
print(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "head.md"), encoding="utf-8").read().rstrip())
table("Run time, seconds", both(core["Run time"], core["langs run time"]), ["fledge --release", ONE, "fledge", *own, *langs], "Best of 5.")
table("Peak memory, MB", both(core["Peak memory"], core["langs peak memory"]), [ONE, "fledge", *own, *langs], "Fledge release with one thread, as the others.")
table("Size of the program, KB", both(core["Size of the built program"], core["langs size of the built program"]), ["fledge --release", "fledge", *own, *[l for l in langs if l != "Swift"]],
      "C#, Java and Kotlin with their runtime. Swift is left out: its programs need runtime DLLs beside them, which were not counted.")
big = both(core["Build time of bench/big"], core["langs build"])
NAMES["fledge"] = "Fledge"  # each row says which build it is
table("Larger program (minidb): build time and run time, milliseconds", big, ["fledge", *own, *langs[:-1]], "Median of 5.")
sc = list(next(iter(scr["Run time from source"].values())))
table("Run from source, seconds", scr["Run time from source"], sc, "Median of 5, with the time to compile.")
table("Start-up: hello world, milliseconds", scr["Start-up: hello world"], sc, "Median of 20.")
table("Peak memory when run from source, MB", scr["Peak memory"], sc, "Fledge may use several threads here (sort, pipeline).")


def again(name):
    """the tables of another harness, marked again without ties: {title: (columns, rows)}"""
    out, title, cols = {}, None, None
    for l in open(os.path.join(RAW, name + ".txt"), encoding="utf-8"):
        m = re.search(r'title="([^"]*)"', l)
        if l.startswith("### ") or m:
            title, cols = m[1] if m else l[4:].strip(), None
        elif title and l.startswith("|") and not l.startswith("|---"):
            c = [plain(x) for x in l.strip().strip("|").split("|")]
            if cols is None:
                cols = c[1:]
                out[title] = (cols, {})
            else:
                out[title][1][c[0]] = {k: v for k, v in zip(cols, c[1:]) if v != "–"}
    return out


def show(name, head, title, note=""):
    cols, rows = again(name)[title]
    table(head, rows, [c for c in cols if any(c in r for r in rows.values())], note)


show("threads", "Threads: run time, seconds", "Run time, seconds", "Median of 5, on all 32 logical processors where no thread count is given.")
show("threads", "Threads: peak memory, MB", "Peak memory, MB", "The columns with 1 thread are to be compared with each other, the rest with each other.")
show("jobs", "Shared memory and job graphs: run time, seconds", "Run time, seconds", "Best of 5.")
show("jobs", "Shared memory and job graphs: peak memory, MB", "Peak memory, MB")
show("points", "Points as columns: run time, seconds", "points: run time, seconds", "Best of 5.")
show("points", "Points as columns: peak memory, MB", "points: peak memory, MB")
show("points", "Points run from source, seconds", "points, interpreters: run time, seconds", "Best of 5.")
show("ecs", "Value structs (ECS): run time, seconds", "ecs: run time, seconds", "Best of 5.")
show("ecs", "Value structs (ECS): peak memory, MB", "ecs: peak memory, MB")
rows, kinds = {}, []
for l in open(os.path.join(RAW, "interfaces.txt"), encoding="utf-8"):
    name, *vals = [x.strip() for x in l.split("|")[1:-1]]
    cs = [x.strip() for x in l[l.rindex("(") + 1:l.rindex(")")].split(",")]
    rows[name] = dict(zip(cs, vals))
    kinds += [c for c in cs if c not in kinds]
table("Interfaces and operators: run time, seconds", rows, kinds, "Median of 5.")
show("f32", "f32: run time, seconds", "f32: run time, compiled", "Median of 5.")
show("f32", "f32 run from source, seconds", "f32: run time, interpreters", "Median of 5.")
show("generics", "Generic code: run time, seconds", "Run time of generic code, seconds", "Median of 5.")
show("generics", "Generic code: build time, milliseconds", "Build time of the benchmark, milliseconds", "Median of 5, for Fledge without its cache.")


def public(name, note):
    """the four tables of a suite of bench/public, from the results.json of its bench.py"""
    res = json.load(open(os.path.join(RAW, name + ".json"), encoding="utf-8"))
    for kind, head in (("compiled", name + ": "), ("interp", name + " run from source: ")):
        cols = list(dict.fromkeys(c for r in res.values() for c in r[kind]))
        for key, unit in ("s", "run time, seconds"), ("mb", "peak memory, MB"):
            table(head + unit, {t: {c: f"{v[key]:.3g}" for c, v in r[kind].items()} for t, r in res.items()}, cols, note if key == "s" else "")


public("plb2", "Public suite plb2. Best of 5; slow programs ran 3 times, the slowest once. Rust: no bedcov, as its program prints another answer. Zig: its programs do not compile with Zig 0.17.")
public("awfy", "Public suite Are We Fast Yet, 10 iterations compiled and 1 from source. Best of 5; slow programs ran 3 times, the slowest once.")
public("kostya", "Public suite kostya/benchmarks. Best of 5; slow programs ran 3 times, the slowest once. The brainfuck program mandel.b is left out: "
       "in a trial Fledge did not end within 100 seconds, C took 10.7.")

WORK = ["psum", "pmap", "pipe", "ptree", "psort", "wcount", "utree"]
par = {w: json.load(open(os.path.join(RAW, "parallel", w + ".json"), encoding="utf-8")) for w in WORK}
for kind, head in ("compiled", "Parallel programs"), ("scripting", "Parallel programs from source"):
    for t in ("32", "8", "1"):
        for key, unit in ("s", "run time, seconds"), ("mb", "peak memory, MB"):
            rows = {w: {c: f"{v[key][t]:.3g}" for c, v in par[w][kind].items() if t in v[key] and not v.get("differs")} for w in WORK}
            cols = list(dict.fromkeys(c for r in rows.values() for c in r))
            note = "Best of 3. Without C++, Kotlin and PHP: they need oneTBB, kotlinx.coroutines and fork. Swift has no value where its number of threads cannot be set." if key == "s" else \
                "Python starts worker processes; only the first one is counted." if kind == "scripting" else ""
            table(f"{head}, {t} thread{'s' * (t != '1')}: {unit}", rows, cols, note)

SAME = {"fledge --release": "Fledge release", "fledge --release no-asm": "Fledge release, no SIMD code by hand", "fledge": "Fledge fast", "fledge interp": "Fledge interp",
        "fledge run": "Fledge run", "c": "C", "c stb": "C", "c++": "C++", "rust": "Rust", "rust glam": "Rust", "rust image": "Rust", "rust colored": "Rust",
        "python": "Python", "php": "PHP", "node": "Node.js", "bun": "Bun", "lua": "Lua", "luajit": "LuaJIT", "ruby": "Ruby"}
mods = {}
for f in sorted(os.listdir(os.path.join(RAW, "modules"))):
    for title, (cols, rows) in again("modules/" + f[:-4]).items():
        key = "mb" if "peak memory" in title else "s" if "run time" in title else "ns" if "nanoseconds" in title else None
        if key and rows:
            for r, v in rows.items():
                if not any(c.startswith("fledge") for c in v):  # csv read: no Fledge program in the suite
                    continue
                mods.setdefault((key, "interp" in title), {})[f"{f[:-4]}: {r}"] = {SAME.get(c, c): x for c, x in v.items()}
ORDER = [*dict.fromkeys(SAME.values()), *langs]
for (key, interp), unit in {("s", False): "run time, seconds", ("mb", False): "peak memory, MB", ("s", True): "run time, seconds", ("mb", True): "peak memory, MB"}.items():
    rows = mods[key, interp]
    table(f"Modules{' run from source' if interp else ''}: {unit}", rows, [c for c in ORDER if any(c in r for r in rows.values())],
          "Best of 5, fs and log best of 3. The C programs are built with clang. fs copy mostly measures the disk and Windows Defender." if key == "s" and not interp else "")
table("Calls of C functions from source, nanoseconds a call", mods["ns", True], [c for c in ORDER if any(c in r for r in mods["ns", True].values())])

flag = json.load(open(os.path.join(RAW, "flagship.json"), encoding="utf-8"))
runs = {"time, seconds": {c: f"{x:.3g}" for c, x in flag["run"]["time_s"].items()}, "peak memory, MB": {c: f"{x:.0f}" for c, x in flag["run"]["memory_mb"].items()}}
for one, head in (False, "all threads"), (True, "1 thread"):
    cols = [c for c in runs["time, seconds"] if c.endswith(", 1 thread") == one]
    table(f"Larger program (logscope), {head}", runs, cols, "Reads 361 MB of logs with bench/flagship. Best of 5 times, median memory. Rust and Go build their own SQLite, C# takes the one of its package. "
          "Java, Kotlin, Swift and Zig are left out: they need .jar files or libraries of the system." if not one else "")
build = {r: {c: f"{x:.3g}" for c, x in v.items()} for r, v in flag["build"]["build_s"].items()}
table("Larger program (logscope): build time, seconds", build, list(dict.fromkeys(c for v in build.values() for c in v)), "Best of 2.")
table("Larger program (logscope): lines of source", {"lines": {c: v["lines_raw"] for c, v in flag["source"].items() if c in ("Fledge", "Rust", "C#", "Go")}}, ["Fledge", "Rust", "C#", "Go"])
