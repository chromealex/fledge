"""The two summaries of the benchmarks, compilers and interpreters: bench/summary.json, their charts and their place in
README.md. `python3 bench/charts.py` without arguments runs it; nothing here is measured or typed by hand.

Reads:  bench/programs.json             the ten programs and hello (written by bench/run.py --save)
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
- README.md shows one line per language, in its usual mode, and of the other modes (another engine, other build
  options) the one with the best average run time over the first suite. summary.json has all of them.
"""
import html, json, math, os, re

from marks import TOL, mark_row, ties

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CHARTS = os.path.join(HERE, "charts")
PAGE = "https://chromealex.github.io/fledge/bench"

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
    ("fledge-interp", "Fledge interpret", ["Fledge interp"], "fdg", "fledge run --interpret", True),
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
# the shaders of bench/shaders/real whose original is WGSL; the others' is GLSL ("original" in its results.json)
WGSL_ORIGINALS = {"bloom_down", "bloom_up", "tonemap", "taa", "scan"}
LEFT_OUT = [
    {"what": "bench/modules", "why": "most languages use a library there, often written in C, and few tests have every language"},
    {"what": "Benchmarks Game programs of bench/parallel and bench/public",
     "why": "the published programs use other algorithms and hand tuning than the Fledge ports, and some languages have none"},
    {"what": "http of bench/parallel", "why": "measured in requests per second, not in time"},
    {"what": "bench/flagship, bench/big, bench/generics, bench/f32, bench/threads, bench/jobs",
     "why": "only Rust, C or C++ to compare with, or another unit; bench/big has build times"},
    {"what": "the smaller size of each shader in bench/shaders/real",
     "why": "passes under 0.2 ms vary from run to run; the larger size is shown"},
    {"what": "peak memory of Python and PHP in the parallel programs",
     "why": "they start processes, and only the first one was measured"},
]


def load(path):
    with open(os.path.join(HERE, path), encoding="utf-8") as f:
        return json.load(f)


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
            "series": series, "average": avg, "notes": list(notes), "source": source}


def programs_group(id, name, table, langs, suites, first):
    """CPU, memory and tokens of one group; first: the programs of the suite from bench/programs.json"""
    d = load("programs.json")[table]
    par = {w: load(f"parallel/results/{w}.json") for w in PARALLEL if os.path.exists(os.path.join(HERE, f"parallel/results/{w}.json"))}
    par = {w: r for w, r in par.items() if r.get(table)}
    counts = load("tokens.json")["files"]
    cpu, mem, tok = ({l[0]: {} for l in langs} for _ in range(3))
    for lang, _, cols, ext, _, _ in langs:
        for p in first:
            cpu[lang][p] = pick(d["time_s"][p], cols)
            mem[lang][p] = pick(d["memory_mb"].get(p, {}), cols)
            if ext:
                tok[lang][p] = counts.get(f"bench/{p}/{p}.{ext}")
        for w, r in par.items():
            v = pick(r[table], cols)
            if not v or v.get("differs"):
                continue
            cpu[lang][w] = v["s"].get("28")
            if lang not in ("python", "php"):  # LEFT_OUT
                mem[lang][w] = v["mb"].get("28")
            tok[lang][w] = counts.get(v.get("src"))
    f = cpu["fledge"]
    order = [sorted(first, key=lambda t: (f[t], t)), sorted(par, key=lambda t: (f[t], t))]
    meta = [r["meta"][table] for r in par.values()]
    loads = [m[k] for m in meta for k in ("load_before", "load_after")]
    suites = [{"id": "programs", "name": suites[0], "measured": d["measured"], "tests": order[0]},
              {"id": "parallel", "name": suites[1], "tests": order[1],
               "measured": f"Apple M3 Ultra, macOS 15.6, {min(m['date'] for m in meta)[:10]}, load {min(loads):.0f}-{max(loads):.0f}, best of {meta[0]['runs']}"}]
    tests = order[0] + order[1]
    start = "Time from start to end of the process" + ("." if table == "compiled" else ", with checking and compiling.")
    src = ["bench/programs.json", "bench/parallel/results"]
    return {"id": id, "name": name, "baseline": "fledge",
            "languages": [{"id": l[0], "name": l[1], "mode": l[4], "usual": l[5]} for l in langs],
            "suites": suites, "metrics": {
                "cpu": metric(langs, cpu, tests, "s", "run time", "run time", src, [start]),
                "memory": metric(langs, mem, tests, "MB", "peak memory", "peak memory", src,
                                 [] if table == "compiled" else ["Python and PHP start processes for the parallel programs, which were not measured together, so they have no points there."]),
                "tokens": metric(langs, tok, tests, "tokens", "size of the source", "tokens of source (o200k_base)", ["bench/tokens.json"],
                                 ["Without comments and blank lines."]),
            }}, {t: {"name": t, "what": WHAT[t], "source": f"bench/parallel/fledge/{t}.fdg" if t in par else f"bench/{t}/{t}.fdg"} for t in tests}


def gpu():
    """GPU times: the five small shaders (a table of bench/shaders/README.md) and the real ones, at their larger size"""
    text = open(os.path.join(HERE, "shaders", "README.md"), encoding="utf-8").read()
    head, rows = table_after(text, "shaders-gpu-time")
    small = {r[0]: {c: number(v) for c, v in zip(head, r[1:])} for r in rows}
    big = {}
    for name, v in load("shaders/real/results.json")["gpu"]:  # the last size of a shader is the larger one
        n, size = name.split(" ")
        v = dict(v)
        v["wgsl" if n in WGSL_ORIGINALS else "glsl"] = v.pop("original")
        big[n] = (size, v)
    vals = {l[0]: {**{t: pick(v, l[2]) for t, v in small.items()}, **{t: pick(v, l[2]) for t, (_, v) in big.items()}} for l in SHADERS}
    f = vals["fledge"]
    order = [sorted(small, key=lambda t: (f[t], t)), sorted(big, key=lambda t: (f[t], t))]
    cap = lambda s: re.search(r'caption="([^"]*)"', s).group(1)
    real = open(os.path.join(HERE, "shaders", "real", "results.md"), encoding="utf-8").read()
    m = metric(SHADERS, vals, order[0] + order[1], "ms", "GPU time of a shader", "GPU time",
               ["bench/shaders/README.md", "bench/shaders/real/results.json"],
               ["The languages are shader languages here. Every version gives the same output."])
    m["languages"] = [{"id": l[0], "name": l[1], "mode": l[3], "usual": l[4]} for l in SHADERS]
    m["suites"] = [{"id": "small", "name": "small shaders", "measured": cap(text[text.index("<!-- chart: shaders-gpu-time"):]), "tests": order[0]},
                   {"id": "real", "name": "shaders of open projects, 4K", "measured": cap(real), "tests": order[1]}]
    return m, {t: {"name": t, "what": f"{t} at {big[t][0]}" if t in big else f"{t}, small shader",
                   "source": f"bench/shaders/real/ports/{t}.fdg" if t in big else f"bench/shaders/src/{t}.fdg"} for t in order[0] + order[1]}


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


def in_readme(m):
    """README.md's languages: the usual modes, and of the other modes measured on the whole first suite the one with
    the best average run time"""
    first = len(m["suites"][0]["tests"])
    mean = lambda k: average(m["series"][k][:first], m["series"]["fledge"][:first])["ratio"]
    out = [l["id"] for l in m["languages"] if l["usual"] and l["id"] in m["series"]]
    rest = [l["id"] for l in m["languages"] if not l["usual"] and not l["id"].startswith("fledge") and l["id"] in m["series"]
            and None not in m["series"][l["id"]][:first]]
    return out + ([min(rest, key=mean)] if rest else [])


def build():
    compilers, t1 = programs_group("compilers", "Compilers", "compiled", COMPILERS,
                                   ["ten programs", "parallel programs, 28 threads"], PROGRAMS)
    interpreters, t2 = programs_group("interpreters", "Interpreters", "scripting", INTERPRETERS,
                                      ["ten programs and hello", "parallel programs, 28 threads"], PROGRAMS + ["hello"])
    g, t3 = gpu()
    c = compilers["metrics"]
    compilers["metrics"] = {"cpu": c["cpu"], "gpu": g, "memory": c["memory"], "tokens": c["tokens"]}
    interpreters["no_gpu"] = "These languages have no programs for the GPU, so there is nothing to compare."
    for grp in (compilers, interpreters):
        show = in_readme({**grp["metrics"]["cpu"], "languages": grp["languages"], "suites": grp["suites"]})
        for l in grp["languages"]:
            l["readme"] = l["id"] in show
    for l in g["languages"]:
        l["readme"] = l["usual"]
    return {"format": 1, "tolerance": TOL, "groups": [compilers, interpreters], "tests": {**t1, **t2, **t3}, "left_out": LEFT_OUT}


def dump(x, ind=0):
    """JSON with one line per innermost list or object, so that a change of numbers is a short diff"""
    pad = " " * (ind + 1)
    if isinstance(x, dict) and any(isinstance(v, (dict, list)) for v in x.values()):
        return "{\n" + ",\n".join(f"{pad}{json.dumps(k)}: {dump(v, ind + 1)}" for k, v in x.items()) + "\n" + " " * ind + "}"
    if isinstance(x, list) and any(isinstance(v, dict) for v in x):
        return "[\n" + ",\n".join(pad + dump(v, ind + 1) for v in x) + "\n" + " " * ind + "]"
    return json.dumps(x, ensure_ascii=False)
