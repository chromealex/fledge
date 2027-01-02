"""The two summaries of the benchmarks, compilers and interpreters: bench/summary.json, their charts and their place in
README.md. `python3 bench/charts.py` without arguments runs it; nothing here is measured or typed by hand.

Reads:  bench/programs.json             the ten programs and hello (written by bench/run.py --save)
        bench/parallel/pipe-cpu.json, bench/parallel/channel-latency.json   paired channel measurements
        bench/parallel/results/*.json   the parallel programs (written by bench/parallel/bench.py)
        bench/tokens.json               source sizes in o200k_base tokens (written by node bench/tokens.cjs --save)
        bench/shaders/README.md, bench/shaders/real/results.json   GPU times
Writes: bench/summary.json (fields: bench/README.md, "bench/summary.json"), bench/charts/summary-*.svg, the tables of
        the ten programs in bench/README.md, and the block between <!-- summary --> and <!-- /summary --> in README.md.

Rules (also in bench/README.md):
- Tests: every program that the languages of the group have in the same form: the ten programs (and hello for the
  interpreters) and the seven parallel programs of bench/parallel. Left out, with the reason: LEFT_OUT below.
- A chart shows measured values in one unit. A language without a test has no point there and its line has a gap.
- Order of the tests: each suite from Fledge's fastest to its slowest program, the same for every metric of a group.
- Average of a language: geometric mean of value / Fledge's value over the tests both have; values within the
  tolerance of bench/marks.py count as equal.
- README.md shows each language in its usual mode, and also in its fastest other mode (another engine, other build
  options) if that beats the usual one by more than the tolerance, on average over the tests both have. summary.json has all.
"""
import html, json, math, os, re, statistics

from marks import LEGEND, TOL, mark_row, ties

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CHARTS = os.path.join(HERE, "charts")
LINK = "bench/README.md"  # where the charts of README.md lead; https://chromealex.github.io/fledge/bench once that page is there

# id, name, columns in programs.json and bench/parallel, extension of the source, mode, usual mode of its language
COMPILERS = [
    ("fledge", "Fledge", ["Fledge release"], "fdg", "fledge build --release", True),
    ("c", "C", ["C"], "c", "-O3, the faster of clang and gcc", True),
    ("cpp", "C++", ["C++"], "cpp", "clang++ -O3", True),
    ("rust", "Rust", ["Rust"], "rs", "rustc -O3", True),
    ("zig", "Zig", ["Zig"], "zig", "ReleaseSafe, which keeps the checks", True),
    ("go", "Go", ["Go"], "go", "go build", True),
    ("swift", "Swift", ["Swift"], "swift", "swiftc -O", True),
    ("csharp", "C#", ["C#"], "cs", ".NET with its JIT", True),
    ("java", "Java", ["Java"], "java", "OpenJDK", True),
    ("kotlin", "Kotlin", ["Kotlin"], "kt", "on the JVM", True),
    ("zig-fast", "Zig fast", ["Zig fast"], "zig", "ReleaseFast, no checks", False),
    ("csharp-aot", "C# AOT", ["C# AOT"], "cs", ".NET NativeAOT", False),
    ("fledge-fast", "Fledge fast", ["Fledge fast"], "fdg", "fledge build", False),
    ("zero", "Zero", ["Zero"], "0", "Zero 0.3.4, release-fast", False),
    ("asm", "Assembly", ["ASM ARM"], None, "hand-written ARM64, plain", False),
    ("asm-opt", "Assembly, optimised", ["ASM ARM opt"], None, "hand-written ARM64, tuned", False),
]
INTERPRETERS = [
    ("fledge", "Fledge run", ["Fledge run"], "fdg", "fledge run, compiled in memory", True),
    ("fledge-interp", "Fledge interp", ["Fledge interp"], "fdg", "fledge run --interpret", True),
    ("node", "Node.js", ["Node.js"], "js", "JavaScript", True),
    ("python", "Python", ["Python"], "py", "CPython", True),
    ("php", "PHP", ["PHP"], "php", "with opcache, no JIT", True),
    ("ruby", "Ruby", ["Ruby YJIT", "Ruby"], "rb", "with YJIT", True),
    ("lua", "Lua", ["Lua", "Lua 5.5", "Lua 5.4"], "lua", "PUC Lua", True),
    ("luajit", "LuaJIT", ["LuaJIT"], "lua", "Lua 5.1 with a JIT", False),
    ("bun", "Bun", ["Bun"], "js", "JavaScript", False),
    ("deno", "Deno", ["Deno"], "js", "JavaScript", False),
    ("pypy", "PyPy", ["PyPy"], "py", "Python with a JIT", False),
    ("php-jit", "PHP JIT", ["PHP JIT"], "php", "opcache.jit=tracing", False),
]
SHADERS = [
    ("fledge", "Fledge", ["fledge"], "straight to MSL", True),
    ("glsl", "GLSL", ["glsl"], "through SPIR-V", True),
    ("hlsl", "HLSL", ["hlsl"], "through SPIR-V", True),
    ("wgsl", "WGSL", ["wgsl"], "through SPIR-V (naga)", True),
    ("msl", "MSL", ["msl"], "hand-written Metal", True),
    ("slang", "Slang", ["slang"], "straight to MSL", True),
    ("rust-gpu", "rust-gpu", ["rust-gpu"], "through SPIR-V", True),
    ("fledge-spirv", "Fledge, SPIR-V", ["fledge via SPIR-V"], "through SPIR-V", False),
    ("slang-spirv", "Slang, SPIR-V", ["slang via SPIR-V"], "through SPIR-V", False),
]
WHAT = {
    "fib": "fib(42) by recursion", "sieve": "primes below 50 million", "matmul": "two 800x800 matrices multiplied",
    "nbody": "five planets, 5 million steps", "collatz": "Collatz steps of the first 5 million numbers",
    "words": "words counted in a map", "trees": "binary trees built and dropped", "sort": "records sorted",
    "text": "lines of text taken apart and written again", "pipeline": "numbers filtered, mapped and summed",
    "hello": "prints hello: start-up",
    "psum": "Collatz steps added up by a parallel loop", "pmap": "a big array filled in parallel",
    "pipe": "small messages through channels to workers", "ptree": "trees built with fork and join",
    "psort": "a parallel sort of numbers", "wcount": "words of a big file counted by many threads",
    "utree": "an uneven tree of tasks",
}
PROGRAMS = ["fib", "sieve", "matmul", "nbody", "collatz", "words", "trees", "sort", "text", "pipeline"]
PARALLEL = ["psum", "pmap", "pipe", "ptree", "psort", "wcount", "utree"]
# Fledge's numbers of the parallel programs are stale while they are older than this change; the mark and the notes under
# the charts go away once all are measured after that date
CHANGED = "2026-12-19 13:00"
OLD = "* Fledge was measured before the latest changes to channels and parallel loops; these programs are being measured again."
STALE = "Earlier Fledge build for {n} parallel programs. See the dates in each table."
# notes under the charts of the website (bench/summary.json) until the final run; README.md says the same above its charts
PRELIMINARY = "Preliminary: measured from 18 to 24 December 2026 with builds before 1.0, while other programs were running."
CLOCK = ("The ten programs: a single run can be wrong by 50 to 120 ms, because macOS corrected the time during the measurements and "
         "the timer followed it. The next full run uses another clock.")
# the languages of bench/compile.py
COMPILE = ["fledge", "c", "cpp", "rust", "zig", "go", "swift", "csharp", "java", "kotlin", "zig-fast", "csharp-aot"]
# bench/parallel builds its Zig programs with ReleaseFast
PARALLEL_AS = {"zig": [], "zig-fast": ["Zig"]}
# the shaders of bench/shaders/real whose original is WGSL; the others' is GLSL ("original" in its results.json)
WGSL_ORIGINALS = {"bloom_down", "bloom_up", "tonemap", "taa", "scan"}
LEFT_OUT = [
    {"what": "bench/modules", "why": "most languages use a library there, often written in C, and few tests have every language"},
    {"what": "Benchmarks Game variants in bench/parallel",
     "why": "the published programs use other algorithms and hand tuning than the Fledge ports, and some languages have none"},
    {"what": "http of bench/parallel", "why": "measured in requests per second, not in time"},
    {"what": "bench/flagship, bench/big, bench/generics, bench/f32, bench/threads, bench/jobs",
     "why": "only Rust, C or C++ to compare with, or another unit; bench/big has build times"},
    {"what": "the smaller size of each shader in bench/shaders/real",
     "why": "passes under 0.2 ms vary from run to run; the larger size is shown"},
    {"what": "peak memory of Python and PHP in the parallel programs",
     "why": "they start processes, and only the first one was measured"},
]


REAL = {"what": "bench/shaders/real", "why": "its ports were corrected on 19 December 2026 and their GPU times are to be measured again"}


def load(path):
    with open(os.path.join(HERE, path), encoding="utf-8") as f:
        return json.load(f)


def size_again(part):
    """the Fledge columns of the size tables, when bench/sizes.py measured them again later"""
    return f"; Fledge sizes: {part['size_measured']}" if "size_measured" in part else ""


def measured(part):
    """machine, date and load of a part of programs.json, with the programs that were measured again later"""
    again = {}
    for p, how in part.get("again", {}).items():
        again.setdefault(how, []).append(p)
    return "; ".join([part["measured"], *(f"{', '.join(ps)}: {how}" for how, ps in again.items())])


def pick(values, names):
    return next((values[n] for n in names if values.get(n) is not None), None)


def average(series, base):
    """geometric mean of series / base over the tests both have, and their number; a tie counts as 1"""
    r = [1.0 if ties(v, b, TOL, False) else v / b for v, b in zip(series, base) if v and b]
    return {"ratio": round(math.exp(sum(map(math.log, r)) / len(r)), 3), "tests": len(r)} if r else None


def metric(langs, values, tests, unit, title, axis, source, notes=()):
    """values: {language: {test: value}}; the series keep the order of tests, null where a language has no value"""
    series = {l[0]: [values[l[0]].get(t) for t in tests] for l in langs if any(values[l[0]].get(t) is not None for t in tests)}
    avg = {k: average(s, series["fledge"]) for k, s in series.items()}
    return {"title": title, "axis": axis, "unit": unit, "scale": "log", "better": "lower", "tests": tests,
            "series": series, "average": avg, "notes": [*([] if unit == "tokens" or final() else [PRELIMINARY]), *notes], "source": source}


def parallel_dates(meta):
    """The full measurement and any later per-column runs recorded by parallel/bench.py."""
    dates = [meta["date"]]
    loads = [meta[k] for k in ("load_before", "load_after")]
    updates = {}
    for note in meta.get("again", []):
        m = re.fullmatch(r"(.+) at ([\d, ]+): (\d{4}-\d\d-\d\d \d\d:\d\d), load ([\d.]+)", note)
        if not m:
            continue
        names, workers, date, load = m.groups()
        dates.append(date)
        loads.append(float(load))
        for name in names.split(", "):
            for count in workers.split(", "):
                updates[name, count] = date
    return dates, loads, updates


def date_span(dates):
    first, last = min(dates)[:10], max(dates)[:10]
    return first if first == last else f"{first} – {last}"


def programs_group(id, name, table, langs, suites, first):
    """CPU, memory and tokens of one group; first: the programs of the suite from bench/programs.json"""
    d = load("programs.json")[table]
    par = {w: load(f"parallel/results/{w}.json") for w in PARALLEL if os.path.exists(os.path.join(HERE, f"parallel/results/{w}.json"))}
    par = {w: r for w, r in par.items() if r.get(table)}
    counts = load("tokens.json")["files"]
    cpu, mem, tok = ({l[0]: {} for l in langs} for _ in range(3))
    timing = {w: parallel_dates(r["meta"][table]) for w, r in par.items()}
    threads = {w: {"date": date_span(ds), "seconds": {}, "updates": par[w]["meta"][table].get("again", [])}
               for w, (ds, _, _) in timing.items()}
    for lang, _, cols, ext, _, _ in langs:
        for p in first:
            cpu[lang][p] = pick(d["time_s"][p], cols)
            mem[lang][p] = pick(d["memory_mb"].get(p, {}), cols)
            if ext:
                tok[lang][p] = counts.get(f"bench/{p}/{p}.{ext}")
        for w, r in par.items():
            v = pick(r[table], PARALLEL_AS.get(lang, cols))
            if not v or v.get("differs"):
                continue
            cpu[lang][w] = v["s"].get("28")
            threads[w]["seconds"][lang] = v["s"]
            if lang not in ("python", "php"):  # LEFT_OUT
                mem[lang][w] = v["mb"].get("28")
            tok[lang][w] = counts.get(v.get("src"))
    f = cpu["fledge"]
    order = [sorted(first, key=lambda t: (f[t], t)), sorted(par, key=lambda t: (f[t], t))]
    meta = [r["meta"][table] for r in par.values()]
    dates = [d for ds, _, _ in timing.values() for d in ds]
    loads = [n for _, ns, _ in timing.values() for n in ns]
    suites = [{"id": "programs", "name": suites[0], "measured": measured(d), "tests": order[0]},
              {"id": "parallel", "name": suites[1], "tests": order[1],
               "measured": f"Apple M3 Ultra, macOS 15.6, {date_span(dates)}, load {min(loads):.0f}-{max(loads):.0f}, best of {meta[0]['runs']}"}]
    tests = order[0] + order[1]
    start = "Time from start to end of the process" + ("." if table == "compiled" else ", with checking and compiling.")
    src = ["bench/programs.json", "bench/parallel/results"]
    base = "Fledge release" if table == "compiled" else "Fledge run"
    old = [t for t in par if timing[t][2].get((base, "28"), par[t]["meta"][table]["date"]) < CHANGED]
    notes = [STALE.format(n=len(old))] if old else []
    if any(updates for _, _, updates in timing.values()):
        notes.append("Dates vary by language. The worker tables list the columns measured again.")
    clock = [] if final() else [CLOCK]
    return {"id": id, "name": name, "baseline": "fledge", "thread_runs": threads, **({"old": OLD, "old_tests": old} if old else {}),
            "languages": [{"id": l[0], "name": l[1], "mode": l[4], "usual": l[5]} for l in langs],
            "suites": suites, "metrics": {
                "cpu": metric(langs, cpu, tests, "s", "run time", "time from start to end" if table == "compiled" else "time from start to end, compiling included", src, [*notes, *clock, start]),
                "memory": metric(langs, mem, tests, "MB", "peak memory", "most memory in use at one time", src,
                                 notes if table == "compiled" else [*notes, "Python and PHP start processes for the parallel programs, which were not measured together, so they have no points there."]),
                "tokens": metric(langs, tok, tests, "tokens", "size of the source", "tokens (o200k_base) without comments", ["bench/tokens.json"],
                                 ["Without comments and blank lines."]),
            }}, {t: {"name": t, "what": WHAT[t], "source": f"bench/parallel/fledge/{t}.fdg" if t in par else f"bench/{t}/{t}.fdg"} for t in tests}


def gpu():
    """GPU times: the five small shaders (a table of bench/shaders/README.md) and the real ones, at their larger size"""
    text = open(os.path.join(HERE, "shaders", "README.md"), encoding="utf-8").read()
    head, rows = table_after(text, "shaders-gpu-time")
    small = {r[0]: {c: number(v) for c, v in zip(head, r[1:])} for r in rows}
    big, res = {}, load("shaders/real/results.json")
    # results without "errors" are of the ports before 19 December 2026, which did not take the same steps as the
    # originals: their times count for nothing
    for name, v in res["gpu"] if "errors" in res else []:  # the last size of a shader is the larger one
        n, size = name.split(" ")
        bad = {c for c, e in dict(res["errors"]).get(name, {}).items() if not e["ok"]}  # its output differs too much
        v = {c: x for c, x in v.items() if c not in bad}
        v["wgsl" if n in WGSL_ORIGINALS else "glsl"] = v.pop("original")
        big[n] = (size, v)
    vals = {l[0]: {**{t: pick(v, l[2]) for t, v in small.items()}, **{t: pick(v, l[2]) for t, (_, v) in big.items()}} for l in SHADERS}
    f = vals["fledge"]
    order = [sorted(small, key=lambda t: (f[t], t)), sorted(big, key=lambda t: (f[t], t))]
    cap = lambda s: re.search(r'caption="([^"]*)"', s).group(1)
    real = open(os.path.join(HERE, "shaders", "real", "results.md"), encoding="utf-8").read()
    m = metric(SHADERS, vals, order[0] + order[1], "ms", "GPU time of shaders", "time of one pass on the GPU",
               ["bench/shaders/README.md", "bench/shaders/real/results.json"],
               ["The languages are shader languages here. Every version gives the same output."]
               + ([] if big else ["Only the five small shaders: the ports of real shaders are to be measured again."]))
    m["languages"] = [{"id": l[0], "name": l[1], "mode": l[3], "usual": l[4]} for l in SHADERS]
    m["suites"] = [{"id": "small", "name": "small shaders", "measured": cap(text[text.index("<!-- chart: shaders-gpu-time"):]), "tests": order[0]},
                   {"id": "real", "name": "shaders of open projects, 4K", "measured": cap(real) if big else "", "tests": order[1]}][:2 if big else 1]
    head, rows = table_after(text, "shaders-compile-time")
    vals = {l[0]: {r[0]: pick({c: number(v) for c, v in zip(head, r[1:])}, l[2]) for r in rows} for l in SHADERS}
    m2 = metric(SHADERS, vals, order[0], "ms", "compile time of shaders", "time of one call of the compiler", ["bench/shaders/README.md"],
                ["MSL is compiled further than the others, to Apple's AIR; rust-gpu runs cargo and rustc."])
    m2["languages"] = [dict(l) for l in m["languages"]]
    m2["suites"] = [{**m["suites"][0], "measured": cap(text[text.index("<!-- chart: shaders-compile-time"):])}]
    return m, {t: {"name": t, "what": f"{t} at {big[t][0]}" if t in big else f"{t}, small shader",
                   "source": f"bench/shaders/real/ports/{t}.fdg" if t in big else f"bench/shaders/src/{t}.fdg"} for t in order[0] + order[1]}, m2


def number(cell):
    try:
        return float(re.sub(r"[🟢🔴*, ]", "", cell))
    except ValueError:
        return None


def table_after(text, chart):
    """header and rows of the table under <!-- chart: NAME"""
    t = re.search(r"(?:^\|.*\n)+", text[text.index(f"<!-- chart: {chart} "):], re.M).group(0).strip().split("\n")
    cells = [[c.strip() for c in l.strip().strip("|").split("|")] for l in t]
    return cells[0][1:], cells[2:]


def in_readme(m, langs):
    """README.md's lines: each language in its usual mode, and also in its fastest other mode if that beats the usual one
    by more than the tolerance, on average over the tests both have. Modes of one language have sources with the same extension."""
    out, series = [], m["series"]
    for l in langs:
        if not l[5]:
            continue
        out.append(l[0])
        if l[3] == "fdg":  # Fledge: run and interp, both usual
            continue
        other = {o[0]: average(series[o[0]], series[l[0]])["ratio"] for o in langs if o[3] == l[3] and not o[5]}
        best = min(other, key=other.get, default=None)
        if best and other[best] < 1 and not ties(other[best], 1, TOL, False):
            out.append(best)
    return out


DEBUG = {"fledge": "fledge build", "c": "clang -O0", "cpp": "clang++ -O0", "rust": "rustc or cargo build without options", "zig": "Debug",
         "go": "go build -gcflags='-N -l'", "swift": "swiftc -Onone", "csharp": "-c Debug", "java": "javac, one kind of build",
         "kotlin": "kotlinc, one kind of build"}


CHECK = {"fledge": "fledge check", "c": "clang -fsyntax-only", "cpp": "clang++ -fsyntax-only", "rust": "rustc --emit=metadata or cargo check",
         "zig": "-fno-emit-bin", "go": "go vet", "swift": "swiftc -typecheck", "csharp": "-p:ProduceOnlyReferenceAssembly=true",
         "java": "javac -XDshould-stop.ifNoError=FLOW"}


def compile_column(p, case, lang, debug):
    """seconds of a build in bench/compile.json; a tool without shared caches has no value of its own for "next" """
    key = lang + " debug" if debug and lang not in ("java", "kotlin") else lang
    if case == "check":
        return p.get("check", {}).get(lang)
    v = p.get(case, {}).get(key)
    return p["clean"].get(key) if v is None and case == "next" else v


def compile_metrics(cpu):
    """build times (bench/compile.py): optimised and debug; none before all tests are measured"""
    d = load("compile.json") if os.path.exists(os.path.join(HERE, "compile.json")) else {}
    progs = d.get("programs", {})
    if not all(t in progs for t in cpu["tests"]):
        return {}
    loads = [x for p in progs.values() for x in p["load"]]
    when = f"{d['machine']}, {min(p['date'] for p in progs.values())}, load {min(loads)}-{max(loads)}, best of {min(p['runs'] for p in progs.values())}"
    out = {}
    for name, title, debug, case in ("compile", "optimised build", False, "next"), ("compile_debug", "debug build", True, "next"), ("compile_check", "check only", True, "check"):
        langs = [l for l in COMPILERS if (l[0] in DEBUG if debug else l[0] in COMPILE) and (case != "check" or l[0] in CHECK)]
        vals = {l[0]: {t: compile_column(progs[t], case, l[0], debug) for t in cpu["tests"]} for l in langs}
        notes = ["The time to build a program that was never built before, with a compiler that was used before."]
        if not debug:
            notes.append("Rust's parallel programs include building their libraries, rayon and crossbeam.")
        m = metric(langs, vals, cpu["tests"], "s", title, "time to look for errors, nothing built" if case == "check" else "time to build a program for the first time", ["bench/compile.json"], notes)
        m["languages"] = [{"id": l[0], "name": l[1], "mode": CHECK[l[0]] if case == "check" else DEBUG[l[0]] if debug else l[4], "usual": l[5]} for l in langs]
        m["suites"] = [{**s, "measured": when} for s in cpu["suites"]]
        out[name] = m
    return out


BUILDS = [("check", "check only", "looking for errors only"), ("debug", "debug build", "a build without optimisation"),
          ("optimised", "optimised build", "an optimised build"),
          ("changed", "optimised build after a change in one file", "an optimised build after a change in one file")]


def big_build():
    """build times of one program, bench/big, from the two tables of bench/README.md, with its kinds of build as tests:
    what README.md shows until bench/compile.json has all programs"""
    text = open(os.path.join(HERE, "README.md"), encoding="utf-8").read()
    rows = {}
    for chart in "langs-build-time-m3", "build-time-m3":
        cols, table = table_after(text, chart)
        for r in table:
            rows.setdefault(r[0], {}).update(zip(cols, map(number, r[1:])))
    langs = [l for l in COMPILERS if l[5]]
    tests = [b[0] for b in BUILDS]
    vals = {l[0]: {t: rows[row].get(l[1]) for t, row, _ in BUILDS} for l in langs}
    f = vals["fledge"]
    quick = {t: sorted((vals[l[0]][t], l[1]) for l in langs if vals[l[0]][t] and vals[l[0]][t] < f[t] and not ties(vals[l[0]][t], f[t], TOL, False)) for t in tests}
    notes = ["One program of about 3,000 lines, written in every language; the programs of the other charts are still to be measured. The average is over the kinds of build."]
    notes += [f"Others are faster at {what}: Fledge takes {f[t]:.0f} ms, {names(f'{n} {v:.0f}' for v, n in quick[t])}." for t, _, what in BUILDS if quick[t]]
    m = metric(langs, vals, tests, "ms", "time to build one program", "time of one call of the compiler", ["bench/README.md"], notes)
    m["languages"] = [{"id": l[0], "name": l[1], "mode": l[4], "usual": l[5], "readme": True} for l in langs]
    cap = re.search(r'caption="([^"]*)"', text[text.index("<!-- chart: build-time-m3 "):]).group(1)
    m["suites"] = [{"id": "big", "name": "one program, 3,000 lines", "measured": cap, "tests": tests}]
    return m, {t: {"name": t, "what": what, "source": "bench/big"} for t, _, what in BUILDS}


def same_tests(m, langs, show, what):
    """a sentence for the modes whose average stands beside their usual mode's, but over fewer tests; "" without any"""
    parts = {}
    for o in langs:
        if o[5] or o[0] not in show or o[0] not in m["series"]:
            continue
        l = next(l for l in langs if l[5] and l[3] == o[3])
        if m["average"][o[0]]["tests"] != m["average"][l[0]]["tests"]:
            a = average(m["series"][o[0]], m["series"][l[0]])
            parts.setdefault(a["tests"], []).append(f"{o[1]} takes {a['ratio']:.2f} of {l[1]}'s {what}")
    return " ".join(f"On the same {n} tests {', '.join(p)}." for n, p in parts.items())


CHANNEL_LANGS = [("fledge", "Fledge release"), ("fledge-fast", "Fledge fast"), ("go", "Go"), ("rust", "Rust"), ("c", "C"), ("cpp", "C++")]


def latency_group():
    """Each point is a median of per-process percentiles, in microseconds."""
    from parallel import channel_latency as latency
    path = "parallel/channel-latency.json"
    d = load(path)
    runs, n = d["rounds"], d["measured_rounds"]
    names = {name for _, name in CHANNEL_LANGS}
    if n < 1 or [r["round"] for r in runs] != list(range(n + 1)):
        raise ValueError(f"{path}: missing latency round")
    for run in runs:
        if set(run["results"]) != names or sorted(run["order"]) != sorted(names):
            raise ValueError(f"{path}: incomplete latency round")
        for series in run["results"].values():
            if len(series) != len(latency.CASES) or any(not 0 < v["p50_ns"] <= v["p95_ns"] <= v["p99_ns"] for v in series):
                raise ValueError(f"{path}: invalid percentiles")
    orders = latency.launch_orders(latency.ALL_PROGRAMS)
    if n % len(orders) or d["settings"] != latency.SETTINGS:
        raise ValueError(f"{path}: incomplete block or wrong thread settings")
    for start in range(1, n + 1, len(orders)):
        if sorted(tuple(r["order"]) for r in runs[start:start+len(orders)]) != sorted(orders):
            raise ValueError(f"{path}: unbalanced launch order")
    if latency.summarize(runs, latency.ALL_PROGRAMS) != d["rows"]:
        raise ValueError(f"{path}: inconsistent latency summary")
    tests, values = {}, {k: {} for k, _ in CHANNEL_LANGS}
    for row in d["rows"]:
        cap, msgs, gap, count = (row[k] for k in latency.CONFIG)
        test = f"rtt-{cap}-{msgs}-{gap}"
        label = f"{cap} × {msgs}" + (f" · {gap} ms gap" if gap else "")
        tests[test] = {"name": label, "what": f"{count:,} exchanges per run", "source": "bench/parallel/channel_latency.fdg"}
        for k, name in CHANNEL_LANGS:
            values[k][test] = row["median"][name]["p99_ns"] / 1000
    ids = list(tests)
    p99 = metric(CHANNEL_LANGS, values, ids, "µs", "p99 round-trip latency", "µs per batch",
                 ["bench/" + path, "bench/parallel/channel_latency.py"], [
                     "Each process skips the first exchange. The chart shows the median of the process p99 values.",
                     "The sender waits for one reply per batch. A pause before sending is outside the measurement."])
    details = f"{d['start'][:10]}, {d['machine']}, {n} measured rounds"
    if all("load" in r for r in runs):
        details += f". System load {runs[0]['load'][0]:.1f} at start and {runs[-1]['load'][0]:.1f} before the last round"
        details += f". Highest sampled one-minute load {max(r['load'][0] for r in runs):.1f}"
    cpu = {}
    if any("process" in r for r in runs):
        if any(set(r.get("process", {})) != names for r in runs):
            raise ValueError(f"{path}: incomplete CPU round")
        for key, name in CHANNEL_LANGS:
            times = []
            for run in runs:
                sample = run["process"][name]
                if (set(sample) != {"user_ms", "system_ms"}
                        or any(not math.isfinite(v) or v < 0 for v in sample.values())
                        or sum(sample.values()) <= 0):
                    raise ValueError(f"{path}: invalid CPU time for {name}")
                if run["round"]:
                    times.append(sample["user_ms"] + sample["system_ms"])
            cpu[key] = {"min": min(times), "median": statistics.median(times), "max": max(times)}
    return {"id": "rtt", "name": "Channel latency", "baseline": "fledge", "metrics": {"p99": p99}, "process_ms": cpu,
            "languages": [{"id": k, "name": name, "readme": True} for k, name in CHANNEL_LANGS],
            "suites": [{"name": "Queue capacity × messages per batch", "tests": ids, "measured": details}], "tests": tests}


def channel_group():
    """A paired comparison. Keep medians separate from the best-of-three tables."""
    path = "parallel/pipe-cpu.json"
    d = load(path)
    rows = d["results"]
    counts = [row["workers"] for row in rows]
    if counts != [1, 4, 8, 16, 28]:
        raise ValueError(f"{path}: missing or duplicate worker count")
    ids = [f"pipe-{n}" for n in counts]
    langs = CHANNEL_LANGS
    metrics = {}
    for key, field, title, axis in [
            ("wall", "wall_ms", "elapsed time", "start to finish"),
            ("process", "cpu_ms", "process CPU time", "user + system across all threads")]:
        values = {k: {} for k, _ in langs}
        for test, row in zip(ids, rows):
            for k, col in langs:
                samples = [s for s in row["samples"] if s["language"] == col]
                if sorted(s["round"] for s in samples) != list(range(d["runs"] + 1)):
                    raise ValueError(f"{path}: incomplete series for {test} {col}")
                measured = [s for s in samples if s["round"]]
                med = statistics.median(s["wall_ms"] if key == "wall" else s["user_ms"] + s["system_ms"] for s in measured)
                if med != row["median"][col][field] or not math.isfinite(med) or med <= 0:
                    raise ValueError(f"{path}: inconsistent {test} {col} {field}")
                values[k][test] = med
        metrics[key] = metric(langs, values, ids, "ms", title, axis, ["bench/" + path, "bench/parallel/pipe_cpu.py"], [
            "Each queue holds 1,024 messages. Rust uses crossbeam-channel, C uses pthreads and C++ uses oneTBB.",
            "The warm-up is excluded. Go sets GOMAXPROCS to the worker count. The other programs can also run the producer and collector on separate cores."])
    clang = d["c"] if d["cpp"] == d["c"] else d["c"] + ", " + d["cpp"]
    details = (f"{d['date']}, {d['machine']}, {d['fledge']}, {d['go']}, {d['rust']}, {clang}, median of {d['runs']}. "
               f"System load {d['load_before'][0]:.1f} at start and {d['load_after'][0]:.1f} at end")
    return {"id": "pipe", "name": "Channels", "baseline": "fledge", "metrics": metrics,
            "languages": [{"id": k, "name": name, "readme": True} for k, name in langs],
            "suites": [{"name": f"pipe · {d['size']:,} messages", "tests": ids, "measured": details}],
            "tests": {t: {"name": f"{n} worker" + ("s" if n != 1 else ""), "source": "bench/parallel/fledge/pipe.fdg"}
                      for n, t in zip(counts, ids)}}


PUBLIC_SUITES = [("clbg", "Computer Language Benchmarks Game"), ("plb2", "plb2"),
                 ("kostya", "kostya/benchmarks"), ("hanabi", "Hanabi PLB"), ("awfy", "Are We Fast Yet")]


def repeat_times(folder, task, mode, filename, results):
    """Keep the spread of measured times separate from the best-run rankings."""
    size = "full" if mode == "compiled" else "interp"
    with open(os.path.join(HERE, "public", folder, filename), encoding="utf-8") as f:
        rows = [r for r in map(json.loads, f) if r["size"] == size]
    if {r["column"] for r in rows} != set(results):
        raise ValueError(f"{filename}: missing or extra programs for {task} {mode}")
    cpu = any("cpu_us" in r for r in rows)
    if cpu and any(type(r.get("cpu_us")) is not int or r["cpu_us"] <= 0 for r in rows):
        raise ValueError(f"{filename}: missing or invalid process CPU time for {task} {mode}")
    times = {}
    for name, result in results.items():
        runs = [r for r in rows if r["column"] == name]
        seconds = [r["s"] for r in runs]
        if (not runs or [r["repeat"] for r in runs] != list(range(1, result["runs"] + 1))
                or any((r["suite"], r["task"], r["status"]) != (folder, task, "ok") for r in runs)
                or any(not math.isfinite(x) or x <= 0 for x in seconds)
                or any(type(r.get("rss_kib")) is not int or r["rss_kib"] <= 0 for r in runs)
                or min(r["rss_kib"] for r in runs) / 1024 != result["mb"]
                or round(min(seconds), 4) != result["s"]):
            raise ValueError(f"{filename}: inconsistent runs for {task} {name}")
        times[name] = dict(count=len(seconds), low=min(seconds), median=statistics.median(seconds), high=max(seconds))
        if cpu:
            times[name]["cpu_ms"] = statistics.median(r["cpu_us"] for r in runs) / 1000
    return times


def public_groups():
    """Keep distinct inputs and language baselines for each public suite and mode."""
    groups = []
    for folder, name in PUBLIC_SUITES:
        path = f"public/{folder}/results.json"
        raw = load(path)
        for mode, base in (("compiled", "Fledge release"), ("interp", "Fledge interp")):
            rows, labels, runs, dates, loads = {}, [base], [], [], []
            notes = []
            tests = {}
            for task, row in raw.items():
                if not row[mode]:
                    continue
                chosen = {}
                for col, result in row[mode].items():
                    lang = col.split(" #")[0]
                    if lang == "Ruby" and not row.get("native"):
                        continue  # The old x86-64 build ran under Rosetta.
                    if any(not math.isfinite(result[k]) or result[k] <= 0 for k in ("s", "mb", "runs")):
                        raise ValueError(f"{path}: invalid result for {task} {col}")
                    # As in public/common.py, keep memory from the fastest program.
                    if lang not in chosen or result["s"] < chosen[lang]["s"]:
                        chosen[lang] = result
                if base not in chosen:
                    raise ValueError(f"{path}: missing {base} for {task}")
                rows[task] = chosen
                labels.extend(lang for lang in chosen if lang not in labels)
                runs.extend(x["runs"] for x in chosen.values())
                info = row.get(mode + "_run", row)
                tests[task] = {"name": info.get(mode + "_label", task),
                               "date": info.get(mode + "_date", info["date"])}
                # A compiler-only rerun replaces the sample link for that mode too.
                if info.get(mode + "_note"):
                    notes.append(info[mode + "_note"])
                if info.get("samples_file"):
                    tests[task]["source"] = f'bench/public/{folder}/{info["samples_file"]}'
                    tests[task]["repeats"] = repeat_times(folder, task, mode, info["samples_file"], row[mode])
                    tests[task]["interleaved"] = info.get("interleaved", False)
                dates.append(tests[task]["date"])
                loads.extend(info.get(mode + "_load", (info["load_before"], info["load_after"])))
            if not rows:
                continue
            if mode == "interp":
                earlier = [f'{t} ({raw[t]["date"][:10]})' for t in rows
                           if raw[t].get("compiled_run", {}).get("date", "") > raw[t]["date"]]
                if earlier:
                    notes.append("Only the compiled programs were rerun for these tasks. "
                                 "Earlier interpreter results for " + ", ".join(earlier) + ".")
            if folder == "hanabi":
                notes.append("For each language with multiple programs we show the fastest program and its memory.")
                if tests.get("merkletrees", {}).get("date", "").startswith("2026-12-18"):
                    notes.append("The December 18 merkletrees port uses regions. Its result is local only. "
                                 "Hanabi requires individual frees or garbage collection.")
            langs = [("fledge" if label == base else label.lower().replace("++", "pp").replace("#", "sharp").replace(" ", "-"), label)
                     for label in labels]
            count = str(min(runs)) if min(runs) == max(runs) else f"{min(runs)}–{max(runs)}"
            measured = f"Apple M3 Ultra, {date_span(dates)}, load {min(loads):.0f}–{max(loads):.0f}, best of {count}"
            metrics = {}
            for key, field, unit, title, axis in (("time", "s", "s", "run time", "time from start to end"),
                                                  ("memory", "mb", "MB", "peak memory", "peak resident size")):
                values = {k: {t: row[label][field] for t, row in rows.items() if label in row} for k, label in langs}
                m = metric(langs, values, list(rows), unit, title, axis, ["bench/" + path, f"bench/public/{folder}/README.md"], notes)
                score = dict(wins=0, ties=0, losses=0)
                for t in rows:
                    other = [values[k][t] for k, label in langs if not label.startswith("Fledge ") and t in values[k]]
                    if other:
                        v, best = values["fledge"][t], min(other)
                        score["ties" if ties(v, best, TOL, False) else "wins" if v < best else "losses"] += 1
                m["score"] = score
                metrics[key] = m
            # Compare median process CPU separately from the fastest wall time.
            cpu = {k: {} for k, _ in langs}
            by_label = {label: k for k, label in langs}
            for t, test in tests.items():
                for col, sample in test.get("repeats", {}).items():
                    label = col.split(" #")[0]
                    if "cpu_ms" in sample and label in rows[t]:
                        values = cpu[by_label[label]]
                        values[t] = min(sample["cpu_ms"], values.get(t, math.inf))
            if cpu["fledge"]:
                tasks = list(cpu["fledge"])
                sources = [tests[t]["source"] for t in tasks]
                m = metric(langs, cpu, tasks, "ms", "median process CPU time", "user plus system time",
                           sources, ["For multiple implementations the lowest median CPU time is shown."])
                info = [raw[t].get(mode + "_run", raw[t]) for t in tasks]
                days = date_span([x["date"] for x in info])
                load_range = [x[k] for x in info for k in ("load_before", "load_after")]
                counts = [s["count"] for t in tasks for s in tests[t]["repeats"].values()]
                repeats = str(min(counts)) if min(counts) == max(counts) else f"{min(counts)}–{max(counts)}"
                desc = f"Apple M3 Ultra, {days}, load {min(load_range):.0f}–{max(load_range):.0f}, median of {repeats}"
                m["suites"] = [{"name": name, "measured": desc, "tests": tasks}]
                metrics["process"] = m
            groups.append({"id": f"public-{folder}-{mode}", "mode": mode, "name": name, "baseline": "fledge",
                           "languages": [{"id": k, "name": label, "readme": True} for k, label in langs],
                           "suites": [{"name": name, "measured": measured, "tests": list(rows)}],
                           "tests": tests, "metrics": metrics})
    return groups


def build():
    compilers, t1 = programs_group("compilers", "Compilers", "compiled", COMPILERS,
                                   ["ten programs", "parallel programs, 28 threads"], PROGRAMS)
    interpreters, t2 = programs_group("interpreters", "Interpreters", "scripting", INTERPRETERS,
                                      ["ten programs and hello", "parallel programs, 28 threads"], PROGRAMS + ["hello"])
    g, t3, g2 = gpu()
    c = compilers["metrics"]
    compilers["metrics"] = {"cpu": c["cpu"], "gpu": g, "gpu_compile": g2, "memory": c["memory"], "tokens": c["tokens"]}
    interpreters["no_gpu"] = "These languages have no programs for the GPU, so there is nothing to compare."
    built = compile_metrics({**c["cpu"], "suites": compilers["suites"]})
    for grp, langs in (compilers, COMPILERS), (interpreters, INTERPRETERS):
        show = in_readme(grp["metrics"]["cpu"], langs)
        for l in grp["languages"]:
            l["readme"] = l["id"] in show
        for name, what in (("cpu", "time"), ("memory", "memory")):
            grp["metrics"][name]["same_tests"] = same_tests(grp["metrics"][name], langs, show, what)
    shown = {l["id"] for l in compilers["languages"] if l["readme"]}
    for name, m in built.items():
        for l in m["languages"]:
            l["readme"] = l["id"] in shown
        compilers["metrics"][name] = m
    if built:
        interpreters["no_compile"] = "These programs run from source, so checking and compiling are part of the run time, and hello shows the start."
    t4 = {}
    if not built:
        compilers["metrics"]["compile"], t4 = big_build()
    for m in (g, g2):
        for l in m["languages"]:
            l["readme"] = l["usual"]
    return {"format": 1, "tolerance": TOL, "groups": [compilers, interpreters], "channels": channel_group(), "latency": latency_group(), "public": public_groups(), "tests": {**t1, **t2, **t3, **t4},
            "left_out": LEFT_OUT if len(g["suites"]) > 1 else [REAL if "shaders/real" in l["what"] else l for l in LEFT_OUT]}


def dump(x, ind=0):
    """JSON with one line per innermost list or object, so that a change of numbers is a short diff"""
    pad = " " * (ind + 1)
    if isinstance(x, dict) and any(isinstance(v, (dict, list)) for v in x.values()):
        return "{\n" + ",\n".join(f"{pad}{json.dumps(k)}: {dump(v, ind + 1)}" for k, v in x.items()) + "\n" + " " * ind + "}"
    if isinstance(x, list) and any(isinstance(v, dict) for v in x):
        return "[\n" + ",\n".join(pad + dump(v, ind + 1) for v in x) + "\n" + " " * ind + "]"
    return json.dumps(x, ensure_ascii=False)


# ---- charts: lines with a marker at every test; light and dark, each for a wide page and for a phone ----

THEMES = {"light": dict(bg="#ffffff", ink="#1f2328", dim="#59636e", grid="#e6e9ec", axis="#b7bec6"),
          "dark": dict(bg="#0d1117", ink="#f0f6fc", dim="#9198a1", grid="#21262d", axis="#4a525c")}
FLEDGE = {"light": "#e8590c", "dark": "#ff8a3d"}
# language -> colour on light, on dark, marker, dashes; the colour, marker and dashes stay with the language in every chart
STYLE = {
    "c": ("#4a69b0", "#86a0e0", "circle", ""), "cpp": ("#2f8573", "#63b3a1", "square", ""),
    "rust": ("#8a6350", "#c29a86", "up", ""), "zig": ("#6f8a2c", "#a3bf5c", "down", ""),
    "zig-fast": ("#6f8a2c", "#a3bf5c", "down-open", "2 3"), "go": ("#2b87ad", "#66b8d8", "diamond", ""),
    "swift": ("#bf4338", "#e8776c", "plus", "6 3"), "csharp": ("#7a5cad", "#ae93e0", "circle-open", "6 3"),
    "java": ("#a87a0c", "#d8ab3f", "square-open", "6 3"), "kotlin": ("#b8558f", "#e08bbb", "cross", "6 3"),
    "fledge-interp": (FLEDGE["light"], FLEDGE["dark"], "circle-open", "5 3"),
    "node": ("#5c8a44", "#8fbf77", "square", ""), "bun": ("#5c8a44", "#8fbf77", "square-open", "6 3"),
    "python": ("#a08410", "#d6bb4a", "up", ""), "php": ("#6670ad", "#9ba5de", "diamond", ""),
    "ruby": ("#b04a52", "#e0858c", "down", ""), "lua": ("#3c5196", "#8094dc", "circle", ""),
    "luajit": ("#3c5196", "#8094dc", "circle-open", "6 3"), "pypy": ("#a08410", "#d6bb4a", "up-open", "6 3"), "php-jit": ("#6670ad", "#9ba5de", "diamond-open", "6 3"),
    "glsl": ("#4a69b0", "#86a0e0", "circle", ""), "hlsl": ("#7a5cad", "#ae93e0", "circle-open", "6 3"),
    "wgsl": ("#2f8573", "#63b3a1", "square", ""), "msl": ("#59636e", "#9198a1", "cross", "6 3"),
    "slang": ("#b8558f", "#e08bbb", "diamond", ""), "rust-gpu": ("#8a6350", "#c29a86", "up", ""),
}
SPARE = ("#59636e", "#9198a1", "plus", "2 3")


def marker(kind, x, y, r, colour, bg):
    shape, hollow = kind.replace("-open", ""), kind.endswith("-open")
    paint = f'fill="{bg}" stroke="{colour}" stroke-width="1.6"' if hollow else f'fill="{colour}" stroke="{bg}" stroke-width="1"'
    p = lambda *q: " ".join(f"{x + a * r:.1f},{y + b * r:.1f}" for a, b in q)
    if shape == "circle":
        return f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r}" {paint}/>'
    if shape in ("plus", "cross"):
        a = r if shape == "plus" else r * .8
        d = f"M{x - a:.1f} {y:.1f}H{x + a:.1f}M{x:.1f} {y - a:.1f}V{y + a:.1f}" if shape == "plus" else \
            f"M{x - a:.1f} {y - a:.1f}L{x + a:.1f} {y + a:.1f}M{x - a:.1f} {y + a:.1f}L{x + a:.1f} {y - a:.1f}"
        return f'<path d="{d}" stroke="{colour}" stroke-width="2.2" fill="none"/>'
    pts = {"square": ((-.85, -.85), (.85, -.85), (.85, .85), (-.85, .85)), "diamond": ((0, -1.2), (1.2, 0), (0, 1.2), (-1.2, 0)),
           "up": ((0, -1.1), (1.1, .9), (-1.1, .9)), "down": ((0, 1.1), (1.1, -.9), (-1.1, -.9))}[shape]
    return f'<polygon points="{p(*pts)}" {paint}/>'


def tick(v, unit):
    if unit == "s":
        return f"{v * 1000:g} ms" if v < 1 else f"{v:g} s"
    if unit == "MB" and v >= 1000:
        return f"{v / 1000:g} GB"
    return f"{v:,.0f}" if unit == "tokens" else f"{v:g} {unit}"


def ratio(a, base):
    return "1" if base else f"{a['ratio']:.2f}x" if a["ratio"] < 9.95 else f"{a['ratio']:.0f}x"


def chart(group, m, theme, narrow):
    """one metric as a line chart; m: an entry of "metrics" """
    T = THEMES[theme]
    k = 0 if theme == "light" else 1
    langs = [l for l in m.get("languages", group["languages"]) if l["readme"] and l["id"] in m["series"]]
    suites = m.get("suites", group["suites"])
    tests = m["tests"]
    W = 390 if narrow else 860
    L, R = (52, 10) if narrow else (62, 196)
    top, plot = (66, 300) if narrow else (64, 340)
    fs = 11 if narrow else 12
    below = 74 if max(map(len, tests)) < 9 else 88
    rows = (len(langs) + 1) // 2
    captions = 12 + 13 * len(suites) if m["unit"] != "tokens" else 0
    H = top + plot + below + (30 + rows * 19 if narrow else 0) + captions
    o = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}" '
         f'font-family="-apple-system,BlinkMacSystemFont,Segoe UI,Noto Sans,Helvetica,Arial,sans-serif" font-size="{fs}" fill="{T["dim"]}">',
         f'<rect width="{W}" height="{H}" fill="{T["bg"]}"/>',
         f'<text x="0" y="17" font-size="{15 if narrow else 16}" font-weight="600" fill="{T["ink"]}">{html.escape(group["name"])}: {m["title"]}</text>',
         f'<text x="0" y="{36 if narrow else 37}">{m["axis"]}, log scale · lower is better</text>']
    # x: one slot per test, one empty slot between suites
    slots = len(tests) + len(suites) - 1
    step = (W - L - R) / slots
    X, n = {}, 0
    for s in suites:
        for t in s["tests"]:
            X[t] = L + step * (n + .5)
            n += 1
        n += 1
    vals = [v for l in langs for v in m["series"][l["id"]] if v]
    lo, hi = math.log10(min(vals)), math.log10(max(vals))
    marks = [c * 10 ** e for e in range(math.floor(lo) - 1, math.ceil(hi) + 1) for c in ((1,) if hi - lo > 2.5 else (1, 2, 5))]
    pad = (hi - lo) * .04
    lo, hi = lo - pad, hi + pad
    Y = lambda v: top + plot * (hi - math.log10(v)) / (hi - lo)
    for v in marks:
        v = float(f"{v:.6g}")
        if lo <= math.log10(v) <= hi:
            o.append(f'<line x1="{L}" y1="{Y(v):.1f}" x2="{W - R}" y2="{Y(v):.1f}" stroke="{T["grid"]}"/>'
                     f'<text x="{L - 7}" y="{Y(v) + 4:.1f}" text-anchor="end">{tick(v, m["unit"])}</text>')
    for i, s in enumerate(suites):
        a, b = X[s["tests"][0]] - step / 2, X[s["tests"][-1]] + step / 2
        name = s["name"].replace("parallel programs, 28 threads", "parallel, 28 threads").replace("shaders of open projects", "open projects") if narrow else s["name"]
        o.append(f'<text x="{(a + b) / 2:.1f}" y="{top - 8}" text-anchor="middle" font-weight="600">{html.escape(name)}</text>')
        o.append(f'<line x1="{a:.1f}" y1="{top + plot}" x2="{b:.1f}" y2="{top + plot}" stroke="{T["axis"]}"/>')
        if i:
            o.append(f'<line x1="{a - step / 2:.1f}" y1="{top - 18}" x2="{a - step / 2:.1f}" y2="{top + plot}" stroke="{T["axis"]}" stroke-dasharray="1 4"/>')
        for t in s["tests"]:
            x, y = X[t] + 3, top + plot + 14
            o.append(f'<text x="{x:.1f}" y="{y}" text-anchor="end" transform="rotate(-{60 if narrow else 45} {x:.1f} {y})">{html.escape(t)}</text>')
    # the base language last, on top of the others
    for l in [l for l in reversed(langs) if l["id"] != "fledge"] + [l for l in langs if l["id"] == "fledge"]:
        main = l["id"] == "fledge"
        st = STYLE.get(l["id"], SPARE)
        colour = FLEDGE[theme] if main else st[k]
        at = dict(zip(tests, m["series"][l["id"]]))
        path = []
        for s in suites:  # a gap where a value is missing and between suites
            pen = "M"
            for t in s["tests"]:
                if at[t]:
                    path.append(f"{pen}{X[t]:.1f} {Y(at[t]):.1f}")
                pen = "L" if at[t] else "M"
        d = "".join(path)
        if main:
            o.append(f'<path d="{d}" fill="none" stroke="{T["bg"]}" stroke-width="7" stroke-linejoin="round"/>')
        o.append(f'<path d="{d}" fill="none" stroke="{colour}" stroke-width="{3.6 if main else 1.5}" stroke-linejoin="round" stroke-linecap="round"'
                 + (f' stroke-dasharray="{st[3]}"' if not main and st[3] else "") + ("" if main else ' stroke-opacity=".8"') + "/>")
        for t in tests:
            if at[t]:
                o.append(marker("circle" if main else st[2], X[t], Y(at[t]), (5.2 if main else 3.6) * (.85 if narrow else 1), colour, T["bg"]))
    # the legend: every language with its average and the number of tests, best first
    order = sorted(langs, key=lambda l: (m["average"][l["id"]]["ratio"], langs.index(l)))
    full = len(tests)
    if narrow:
        lx, ly, col = 0, top + plot + below, (W - 4) / 2
    else:
        lx, ly, col = W - R + 18, top + 8, 0
    o.append(f'<text x="{lx}" y="{ly}" font-size="{fs - 1}">average, {html.escape(next(l["name"] for l in langs if l["id"] == "fledge"))} = 1'
             + (" (number of tests)" if narrow else "") + "</text>")
    if not narrow:
        o.append(f'<text x="{lx}" y="{ly + 14}" font-size="{fs - 1}">(number of tests)</text>')
        ly += 14
    for i, l in enumerate(order):
        main, st, a = l["id"] == "fledge", STYLE.get(l["id"], SPARE), m["average"][l["id"]]
        colour = FLEDGE[theme] if main else st[k]
        x, y = (lx + col * (i // rows), ly + 21 + 19 * (i % rows)) if narrow else (lx, ly + 26 + 25 * i)
        end = x + (col - 14 if narrow else R - 18)
        o.append(f'<line x1="{x}" y1="{y - 4}" x2="{x + 24}" y2="{y - 4}" stroke="{colour}" stroke-width="{3.6 if main else 1.5}"'
                 + (f' stroke-dasharray="{st[3]}"' if not main and st[3] else "") + "/>"
                 + marker("circle" if main else st[2], x + 12, y - 4, 4.6 if main else 3.8, colour, T["bg"])
                 + f'<text x="{x + 31}" y="{y}" fill="{T["ink"]}"{" font-weight=" + chr(34) + "700" + chr(34) if main else ""}>{html.escape(l["name"])}</text>'
                 + f'<text x="{end:.0f}" y="{y}" text-anchor="end"><tspan fill="{T["ink"]}"{" font-weight=" + chr(34) + "700" + chr(34) if main else ""}>{ratio(a, main)}</tspan> ({a["tests"]})</text>')
    if group.get("old") and m["unit"] == "s":  # the mark that the note under the chart explains
        for t in group["old_tests"]:
            v = m["series"]["fledge"][tests.index(t)]
            o.append(f'<text x="{X[t]:.1f}" y="{Y(v) - 8:.1f}" text-anchor="middle" font-size="14" font-weight="700" fill="{T["ink"]}">*</text>')
    y = H - 13 * len(suites) + 5
    for i, s in enumerate(suites if captions else []):
        text = f'{s["name"]}: {s["measured"]}'
        if narrow:
            text = text.replace("Apple ", "").replace(" macOS 15.6,", "").replace("parallel programs, 28 threads", "parallel").replace("shaders of open projects", "projects").replace("Darwin 24.6.0, ", "")
        o.append(f'<text x="0" y="{y + 13 * i}" font-size="10">{html.escape(text)}</text>')
    o.append("</svg>\n")
    return "\n".join(o)


def files(group, name):
    """file names of a chart: {(theme, narrow): path under bench/charts}"""
    return {(t, n): f"summary-{group}-{name}{'-narrow' if n else ''}{'-dark' if t == 'dark' else ''}.svg" for t in THEMES for n in (False, True)}


def draw(data):
    for g in data["groups"]:
        for name, m in g["metrics"].items():
            for (theme, narrow), f in files(g["id"], name).items():
                with open(os.path.join(CHARTS, f), "w", encoding="utf-8", newline="\n") as out:
                    out.write(chart(g, m, theme, narrow))


# ---- the tables of bench/README.md whose numbers are in programs.json and tokens.json, and the block in README.md ----

ROWS = {"fib": "fib(42)", "sieve": "sieve, 50M", "matmul": "matrix multiply, 800x800", "nbody": "n-body, 5M steps", "collatz": "collatz, 5M"}
MAIN = ["Fledge release", "Fledge release, 1 thread", "Fledge fast", "Rust", "C", "C++", "ASM ARM", "ASM ARM opt", "Zero"]
LANGS = ["Fledge release", "Rust", "C", "C#", "C# AOT", "Java", "Kotlin", "Go", "Swift", "Zig", "Zig fast"]
RUNTIMES = ["Fledge run", "Fledge interp", "Node.js", "Bun", "Deno", "PHP", "PHP JIT", "Python", "PyPy", "Ruby YJIT", "Lua", "LuaJIT"]
SOURCES = [("Fledge", "fdg"), ("Rust", "rs"), ("C", "c"), ("C++", "cpp"), ("ASM x86", "asm"), ("C#", "cs"), ("Java", "java"),
           ("Kotlin", "kt"), ("Go", "go"), ("Swift", "swift"), ("Zig", "zig"), ("Zero", "0")]


def table(rows, cols, label=lambda n: n, scale=1, noise=None, per_kb=None):
    """a marked table; a column without any value is left out, one named "Lua" also takes "Lua 5.5" """
    names = {c: next((k for v in rows.values() for k in v if k == c or re.fullmatch(re.escape(c) + r" \d+\.\d+", k)), None) for c in cols}
    cols = [names[c] for c in cols if names[c]]
    out = ["| | " + " | ".join(cols) + " |", "|---|" + "---:|" * len(cols)]
    for n, v in rows.items():
        tol = max([TOL] + [x for c, x in (noise or {}).get(n, {}).items() if c in cols])
        cells = mark_row([f"{v[c] * scale:.3g}" if v.get(c) is not None else "–" for c in cols], tol=tol, per_kb=per_kb, cols=cols)
        out.append(f"| {label(n)} | " + " | ".join(cells) + " |")
    return "\n".join(out) + "\n"


def token_table():
    counts = load("tokens.json")["files"]
    rows = [(p, [counts.get(f"bench/{p}/{p}.{e}") for _, e in SOURCES]) for p in sorted(PROGRAMS)]
    rows.append(("**total**", [sum(c) if None not in c else None for c in zip(*(v for _, v in rows))]))
    out = ["| | " + " | ".join(l for l, _ in SOURCES) + " |", "|---|" + "---:|" * len(SOURCES)]
    return "\n".join(out + [f"| {n} | " + " | ".join(mark_row(["–" if x is None else str(x) for x in v])) + " |" for n, v in rows]) + "\n"


def tables():
    """chart name -> (table, caption or None) of the tables in bench/README.md that are made from data"""
    d = load("programs.json")
    c, s = d["compiled"], d["scripting"]
    cap = lambda t: measured(t).replace("Apple ", "")
    label = lambda n: ROWS.get(n, n)
    hello = lambda n: "hello world" if n == "hello" else n
    only = lambda t, keep: {n: v for n, v in t.items() if (n == "hello") == keep}
    return {
        "run-time-m3": (table(c["time_s"], MAIN, label, noise=c.get("noise")), cap(c)),
        "memory-m3": (table(c["memory_mb"], MAIN, label), cap(c)),
        "size-m3": (table(c["size_kb"], MAIN, label, per_kb=1024), cap(c) + size_again(c)),
        "langs-run-time-m3": (table(c["time_s"], LANGS, label, noise=c.get("noise")), cap(c)),
        "langs-memory-m3": (table(c["memory_mb"], LANGS, label), cap(c)),
        "langs-size-m3": (table(c["size_kb"], LANGS[:1] + ["Fledge static"] + LANGS[1:], label, per_kb=1024), cap(c) + size_again(c)),
        "tokens": (token_table(), None),
        "scripting-run-time": (table(only(s["time_s"], False), RUNTIMES, noise=s.get("noise")), cap(s)),
        "scripting-startup": (table(only(s["time_s"], True), RUNTIMES, hello, 1000, s.get("noise")), cap(s)),
        "scripting-memory": (table(s["memory_mb"], RUNTIMES, hello), cap(s)),
    }


def between(text, name, new):
    a, b = f"<!-- {name} -->", f"<!-- /{name} -->"
    return text[:text.index(a) + len(a)] + "\n" + new + text[text.index(b):]


def write(path, text):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def bench_readme(data):
    path = os.path.join(HERE, "README.md")
    text = open(path, encoding="utf-8").read()
    for name, (new, cap) in tables().items():
        i = text.index(f"<!-- chart: {name} ")
        head, rest = text[:i], text[i:]
        if cap:
            rest = re.sub(r'caption="[^"]*"', lambda _: f'caption="{cap}"', rest, count=1)
        text = head + re.sub(r"(?:^\|.*\n)+", lambda _: new, rest, count=1, flags=re.M)
    text = between(text, "flagship", flagship())
    write(path, between(text, "left out", "".join(f"- {l['what']}: {l['why']}.\n" for l in data["left_out"])))


def flagship():
    """bench/README.md between <!-- flagship --> marks: what bench/flagship shows, from its results.json and repair.json"""
    d, rep = load("flagship/results.json"), load("flagship/repair.json")
    s, mb, size, src = d["run"]["time_s"], d["run"]["memory_mb"], d["size"], d["source"]
    b = d["build"]["build_s"]
    times = [v["Rust"] / v["Fledge"] for v in b.values()]
    both = [x for x in rep if "fdg" in x and "rs" in x]
    fixers = {k: sum(x["rs"].get(k) == "fixed" for x in both) for k in ("cargo fix", "clippy --fix", "machine-applicable", "any suggestion")}
    cc = [x for x in both if x["fdg"]["detected"] == x["rs"]["detected"] == "compile error"]
    text = statistics.median(x["fdg"]["tokens"] for x in cc) / statistics.median(x["rs"]["tokens"] for x in cc)
    tok, mem = src["Fledge"]["tokens"] / src["Rust"]["tokens"], mb["Fledge release"] / mb["Rust"]
    share = lambda r, less, more: f"{abs(1 - r) * 100:.0f}% {less if r < 1 else more}"
    run = ("runs faster" if s["Fledge release"] < s["Rust"] * (1 - TOL) else "runs as fast" if s["Fledge release"] <= s["Rust"] * (1 + TOL) else "runs slower") + " than Rust"
    rows = [("run, all cores", s["Fledge release"], s["Rust"]), ("run, 1 thread", s["Fledge release, 1 thread"], s["Rust, 1 thread"]),
            ("check", *(b["check only"][c] for c in ("Fledge", "Rust")))]
    rows += [(k, b[k]["Fledge"], b[k]["Rust"]) for k in ("release build, clean", "release build after a change of one function")]
    lines = "\n".join(f"| {n} | " + " | ".join(mark_row([f"{x:.3g}", f"{y:.3g}"])) + " |" for n, x, y in rows)
    load_ = max(d["run"]["load"][1], d["build"]["load"][1])
    return f"""
Flagship: `bench/flagship` is logscope, one realistic program of about 750 lines written the usual way in Fledge
and in Rust (serde, regex, csv, rusqlite, rayon). It reads 290 MB of JSON-lines access logs, 77 MB of CSV
application logs and a SQLite table of users, and prints a JSON report (routes with latency percentiles, hours,
sessions, top users joined with their plans, timeouts, failed logins, slow queries); both print the same report
byte for byte. On all cores Fledge {run}. Rust takes {min(times):.2g} to {max(times):.2g} times as long to check and build it; Fledge's
program is {size["Rust"]["as built"] / size["Fledge release"]["as built"]:.1f} times smaller and its source has {share(tok, "fewer", "more")} tokens. Fledge needs {mem:.1f} times the memory of Rust
({mb["Fledge release"] / 1000:.1f} GB against {mb["Rust"] / 1000:.1f} GB; see the open problems there). Of {len(both)} typical agent mistakes put into both, one
`fledge fix` repairs {sum(x["fdg"].get("fledge fix") == "fixed" for x in both)}, one `cargo fix` {fixers["cargo fix"]}, and any of four Rust fix tools {sum(any(x["rs"].get(k) == "fixed" for k in fixers) for x in both)}; Fledge's messages are
{share(text, "shorter", "longer")} in tokens at the median. Apple M3 Ultra, best of {d["runs"]}, load up to {load_:.0f}, {d["date"]}, {d["rustc"].split(" (")[0]} with
`lto = "thin"`, `codegen-units = 1`. Seconds; details in [bench/flagship](flagship/README.md):

<!-- chart: flagship-summary unit=" s" title="logscope (bench/flagship): Fledge and Rust" caption="M3 Ultra, {d["date"]}, load up to {load_:.0f}, best of {d["runs"]}" -->
![logscope (bench/flagship): Fledge and Rust](charts/flagship-summary.svg)

| | Fledge | Rust |
|---|---:|---:|
{lines}

"""


def compile_table():
    """bench/compile.md, from bench/compile.json: every case and both kinds of build"""
    d = load("compile.json")
    progs, names = d["programs"], {l[0]: l[1] for l in COMPILERS}
    order = [t for t in PROGRAMS + PARALLEL if t in progs]
    mean = lambda case, debug: average([compile_column(progs[t], case, "fledge", debug) for t in order], [compile_column(progs[t], "next", "fledge", debug) for t in order])["ratio"]
    first = lambda debug: statistics.median(compile_column(progs[t], "clean", "fledge", debug) - compile_column(progs[t], "next", "fledge", debug) for t in order)
    out = []
    for debug in (False, True):
        for case, title in ("next", "a new program"), ("clean", "every cache empty"), ("rebuild", "after a change of one line"):
            ids = [l for l in COMPILE if not debug or l in DEBUG]
            rows = {t: {names[l]: compile_column(progs[t], case, l, debug) for l in ids} for t in order if case == "next" or "rebuild" in progs[t]}
            if not rows:
                continue  # bench/compile.py --chart does not measure it
            out.append(f"### {'Debug' if debug else 'Optimised'} build, {title}, seconds\n\n{LEGEND}\n\n" + table(rows, [names[l] for l in ids]))
    ids = list(CHECK)
    out.append(f"### Check only, seconds\n\n{LEGEND}\n\n" + table({t: {names[l]: compile_column(progs[t], "check", l, True) for l in ids} for t in order}, [names[l] for l in ids]))
    order = [t for t in order if compile_column(progs[t], "clean", "fledge", False)]
    if order:
        out.append(f"The first build of all with an empty cache takes Fledge {first(False):.2g} s more for an optimised build and "
               f"{first(True):.2g} s more for a debug build (the middle of the {len(order)} programs): it prepares its runtime once.\n")
    order = [t for t in PROGRAMS + PARALLEL if t in progs]
    out.append("Measured: " + d["machine"] + ". " + "; ".join(f"{t} {progs[t]['date']}, load {progs[t]['load'][0]}-{progs[t]['load'][1]}, best of {progs[t]['runs']}"
                                                                     + "".join(f" ({l}: {a['date']}, load {a['load'][0]}-{a['load'][1]})" for l, a in progs[t].get("again", {}).items()) for t in order)
               + ". Builds of more than 2 s: best of 3. Fledge: " + ", ".join(sorted({progs[t].get("again", {}).get("fledge", progs[t])["fledge"] for t in order}))
               + ".\n\nCompilers: " + "; ".join(d["versions"].values()) + ".\n")
    path = os.path.join(HERE, "compile.md")
    write(path, between(open(path, encoding="utf-8").read(), "tables", "\n" + "\n".join(out) + "\n"))


LABEL = {"cpu": "CPU", "compile": "Compile", "gpu": "GPU", "memory": "Memory", "tokens": "Tokens"}
INTRO = {
    "compilers": "Programs built with `fledge build --release`, against other compiled languages.",
    "interpreters": "Programs run from source with `fledge run` (compiled in memory) and `fledge run --interpret`.",
}


def picture(g, name, m):
    f = {k: "bench/charts/" + v for k, v in files(g["id"], name).items()}
    langs = [l for l in m.get("languages", g["languages"]) if l["readme"] and l["id"] in m["series"] and l["id"] != "fledge"]
    avg = ", ".join(f"{l['name']} {ratio(m['average'][l['id']], False)}" for l in sorted(langs, key=lambda l: m["average"][l["id"]]["ratio"]))
    base = next(l["name"] for l in m.get("languages", g["languages"]) if l["id"] == "fledge")
    alt = f"{g['name']}, {m['title']}, {len(m['tests'])} tests. Average, {base} = 1: {avg}."
    # <a> on its own line: then GitHub's markdown keeps all of it as one block
    return (f'<a href="{LINK}">\n <picture>\n'
            f'  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="{f["dark", True]}">\n'
            f'  <source media="(max-width: 600px)" srcset="{f["light", True]}">\n'
            f'  <source media="(prefers-color-scheme: dark)" srcset="{f["dark", False]}">\n'
            f'  <img alt="{html.escape(alt)}" src="{f["light", False]}">\n </picture>\n</a>\n')


def under(m, notes, old=None):
    """the text under a chart"""
    text = " ".join([*(n for n in (m["notes"] if notes else []) if n != PRELIMINARY), *([m["same_tests"]] if m.get("same_tests") else []), *([old.replace("*", "\\*")] if old else [])])
    return f"\n{text}\n" if text else ""


def final():
    """what bench/final.sh wrote after a whole run on a quiet machine: commit and date; {} before that"""
    return load("final.json") if os.path.exists(os.path.join(HERE, "final.json")) else {}


def names(xs):
    xs = list(xs)
    return xs[0] if len(xs) == 1 else ", ".join(xs[:-1]) + " and " + xs[-1]


def standing(g, name, best, unit, better_word):
    """Fledge's place in one metric, in sentences made from the averages: who is better, level and next, and in which
    tests another language of the README is better by more than the tolerance (tokens: without the other modes, which
    run the same source)"""
    m = g["metrics"][name]
    langs = [l for l in m.get("languages", g["languages"]) if l["readme"] and (name != "tokens" or l["usual"])
             and not l["id"].startswith("fledge") and l["id"] in m["series"]]
    ratio_of = {l["name"]: m["average"][l["id"]]["ratio"] for l in langs}
    count = {l["name"]: m["average"][l["id"]]["tests"] for l in langs}
    order = sorted(ratio_of, key=ratio_of.get)
    show = lambda l: f"{l} {ratio_of[l]:.2f}" + (f" (over {count[l]})" if count[l] != len(m["tests"]) else "")
    level = [l for l in order if ties(ratio_of[l], 1, TOL, False)]
    better = [l for l in order if ratio_of[l] < 1 and l not in level]
    worse = [l for l in order if ratio_of[l] > 1 and l not in level]
    f = m["series"]["fledge"]
    lost = [t for i, t in enumerate(m["tests"]) if any(m["series"][l["id"]][i] and m["series"][l["id"]][i] < f[i]
            and not ties(m["series"][l["id"]][i], f[i], TOL, False) for l in langs)]
    over = f"on average over {len(m['tests'])} programs"
    if better:
        text = f"{over[0].upper() + over[1:]}, with Fledge = 1: {', '.join(show(l) for l in better)}"
        text += "".join(f", {l} level" for l in level) + "".join(f", {show(l)}" for l in worse) + "."
    else:
        text = f"Fledge {best} {over}" + (f", level with {names(level)}" if level else "")
        text += f"; next is {worse[0]} with {ratio_of[worse[0]]:.2f} times {unit}." if worse else "."
    if lost:
        text += f" Another language is {better_word} in {len(lost)} of them."
    return text


def interpreted(g):
    """how fledge run --interpret stands against Bun and LuaJIT, on the programs both have"""
    s = g["metrics"]["cpu"]["series"]
    out = []
    for lang, name in ("bun", "Bun"), ("luajit", "LuaJIT"):
        both = [(x, y) for x, y in zip(s["fledge-interp"], s[lang]) if x and y]
        a, b = (average([p[i] for p in both], [f for f, v, w in zip(s["fledge"], s["fledge-interp"], s[lang]) if v and w])["ratio"] for i in (0, 1))
        how = "level with" if ties(a, b, TOL, False) else "ahead of" if a < b else "behind"
        out.append(f"{how} {name} ({a:.2f} against {b:.2f} over {len(both)})")
    return f"That is `fledge run`, which compiles in memory; `fledge run --interpret` is {' and '.join(out)}."


def numbers(data):
    """the numbers of README.md, each with the file that has it"""
    c, i = data["groups"]
    f = load("flagship/results.json")["build"]["build_s"]["check only"]
    text = open(os.path.join(HERE, "README.md"), encoding="utf-8").read()
    cols, rows = table_after(text, "build-time-m3")
    built = {r[0]: dict(zip(cols, r[1:])) for r in rows}
    tok = load("tokens.json")["files"]
    ten = lambda ext: average([tok[f"bench/{p}/{p}.{ext}"] for p in PROGRAMS], [tok[f"bench/{p}/{p}.fdg"] for p in PROGRAMS])["ratio"]
    level = [l[1] for l in COMPILERS if l[0] not in ("fledge",) and l[5] and l[3] != "fdg" and (ten(l[3]) <= 1 or ties(ten(l[3]), 1, TOL, False))]
    g = c["metrics"]["gpu"]
    msl, gc = g["average"]["msl"], c["metrics"]["gpu_compile"]["series"]["fledge"]
    scale = open(os.path.join(HERE, "scale", "README.md"), encoding="utf-8").read()
    million = re.search(r"^\| 1M \| ([\d.]+)", scale[scale.index("<!-- chart: scale-fledge -->"):], re.M).group(1)
    src = lambda path: f"[{path}]({path})"
    avg = src("bench/summary.json")
    change = "optimised build after a change in one file"
    ms = lambda row, lang: f"{number(built[row][lang]):.0f}"
    cols, rows = table_after(open(os.path.join(HERE, "jobs", "README.md"), encoding="utf-8").read(), "jobs-run-time")
    ecs = dict(zip(cols, next(r for r in rows if r[0] == "ecs")[1:]))
    sec = lambda col, digits=1: f"{number(ecs[col]):.{digits}f}"
    out = [
        f"- **Run time, compiled.** {standing(c, 'cpu', 'is the fastest', 'its time', 'faster')} ({avg})",
        f"- **Run time, run from source.** {standing(i, 'cpu', 'is the fastest', 'its time', 'faster')} {interpreted(i)} ({avg})",
        f"- **Tokens**, which an agent reads and writes. {standing(c, 'tokens', 'has the shortest source', 'its tokens', 'shorter')}"
        + (f" Over the ten single programs alone, {names(level)} {'is' if len(level) == 1 else 'are'} level with Fledge or shorter." if level else "")
        + f" ({avg})",
        f"- **Tokens, against languages that run from source.** {standing(i, 'tokens', 'has the shortest source', 'its tokens', 'shorter')} ({avg})",
        f"- **Memory.** {standing(c, 'memory', 'needs the least memory', 'its memory', 'better')} ({avg})",
        f"- **Parallel ECS.** 64 systems over 100,000 entities on an M3 Ultra: {sec('fledge --release', 2)} s on 28 cores, {sec('fledge --release, 1 thread')} s on one thread."
        f" On 28 cores Rust with rayon takes {sec('rust rayon')} s, C++ with a task graph written by hand {sec('c++ threads', 2)} s. ({src('bench/jobs/README.md')})",
        f"- **Checking.** `fledge check` takes {f['Fledge'] * 1000:.0f} ms for a program of about 750 lines, `cargo check` {f['Rust'] * 1000:.0f} ms for the"
        f" same program in Rust ({src('bench/flagship/README.md')}). A generated program of a million lines takes {million} s ({src('bench/scale/README.md')}).",
        f"- **Building.** A program of 3,000 lines: debug build {ms('debug build', 'Fledge')} ms, in C {ms('debug build', 'C')}, in Rust {ms('debug build', 'Rust')};"
        f" optimised build {ms('optimised build', 'Fledge')} ms, in C {ms('optimised build', 'C')}, in Rust {ms('optimised build', 'Rust')};"
        f" the same after a change in one file {ms(change, 'Fledge')} ms, in C {ms(change, 'C')}, in Rust {ms(change, 'Rust')}. ({src('bench/README.md')})",
        f"- **Shaders.** Five small shaders written by hand in Metal's language need {msl['ratio']:.2f} times the GPU time of the Fledge ones."
        f" Fledge compiles one to Metal code in {min(gc):.0f} to {max(gc):.0f} ms. ({src('bench/shaders/README.md')})",
    ]
    return "\n".join(out) + "\n"


def goal(data):
    """how far the goal is, next to it in README.md"""
    cols, rows = table_after(open(os.path.join(HERE, "README.md"), encoding="utf-8").read(), "build-time-m3")
    b = dict(zip(cols, next(r for r in rows if r[0] == "optimised build")[1:]))
    a = data["groups"][0]["metrics"]["cpu"]["average"]
    return (f"Today{', in preliminary numbers' if not final() else ''}: on average C++ takes {a['cpp']['ratio']:.2f} times Fledge's run time, C {a['c']['ratio']:.2f}, Rust {a['rust']['ratio']:.2f} and"
            f" Go {a['go']['ratio']:.2f}. Compiling is not there yet: an optimised build of 3,000 lines takes {number(b['Fledge']):.0f} ms, in C {number(b['C']):.0f} ms and in Rust {number(b['Rust']):.0f} ms."
            " More in [Benchmarks](#benchmarks).\n")


def when():
    """how old the numbers are, in one sentence"""
    d = final()
    if d:
        return f"Measured on {d['date']} at commit {d['commit']} on a quiet {d['machine']}."
    return "**1.0 itself was measured on Windows:** [all tables of 1 January 2027](bench/windows/README.md), on a Core i9-14900K. Do not compare them with the charts below.\n\n**The numbers in the charts are preliminary.** They were measured from 18 to 24 December 2026 with builds of Fledge before 1.0, not with 1.0 itself, on an Apple M3 Ultra while other programs were running. See each chart for dates. Earlier runs can be wrong by about 0.1 s ([why](bench/README.md#the-clock-of-macos)), which reaches the averages too. A full run on a quiet machine is planned after 1.0."


def main_readme(data):
    """the only writer of charts into README.md: the CPU chart of each group, the others folded under it"""
    out = []
    for g in data["groups"]:
        out.append(f"### {g['name']}\n\n{INTRO[g['id']]}\n\n" + picture(g, "cpu", g["metrics"]["cpu"]) + under(g["metrics"]["cpu"], False, g.get("old")))
        for names in ("compile", "compile_debug", "compile_check"), ("gpu", "gpu_compile"), ("memory",), ("tokens",):
            ms = [(n, g["metrics"][n]) for n in names if n in g["metrics"]]
            if ms:
                title = "time to build" if names[0] == "compile" else "GPU time and compile time of shaders" if names[0] == "gpu" else ms[0][1]["title"]
                body = "\n".join(picture(g, n, m) + under(m, names[0] in ("gpu", "compile") and n not in ("compile_debug", "compile_check")) for n, m in ms)
                out.append(f"<details><summary><b>{LABEL[names[0]]}</b>: {title}</summary>\n\n{body}\n</details>\n")
        for k, what in ("no_gpu", "GPU"), ("no_compile", "compile"):
            if g.get(k):
                out.append(f"No {what} chart: {g[k][0].lower()}{g[k][1:]}\n")
    path = os.path.join(ROOT, "README.md")
    with open(path, encoding="utf-8") as f:
        text = between(f.read(), "summary", "\n" + when() + "\n\n" + "\n".join(out) + "\n")
    text = between(text, "numbers", "\n" + numbers(data) + "\n")
    write(path, between(text, "goal", goal(data)))


def main():
    import charts
    data = build()
    write(os.path.join(HERE, "summary.json"), dump(data) + "\n")
    draw(data)
    bench_readme(data)
    if "compile_debug" in data["groups"][0]["metrics"]:
        compile_table()
    charts.charts_in(os.path.join(HERE, "README.md"))
    main_readme(data)
