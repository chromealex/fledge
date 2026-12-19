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
- README.md shows each language in its usual mode, and also in its fastest other mode (another engine, other build
  options) if that beats the usual one by more than the tolerance, on average over the tests both have. summary.json has all.
"""
import html, json, math, os, re

from marks import TOL, mark_row, ties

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
# tests whose numbers of Fledge are older than a change that matters to them: (date of the change, the note under the
# charts), which goes away once the test is measured after that date
OLD = {"pipe": ("2026-12-19 13:00", "* pipe was measured before batch 3, the changes of 19 December to Fledge; it is being measured again.")}
# bench/parallel builds its Zig programs with ReleaseFast
PARALLEL_AS = {"zig": [], "zig-fast": ["Zig"]}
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


REAL = {"what": "bench/shaders/real", "why": "its ports were corrected on 19 December 2026 and their GPU times are to be measured again"}


def load(path):
    with open(os.path.join(HERE, path), encoding="utf-8") as f:
        return json.load(f)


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
            v = pick(r[table], PARALLEL_AS.get(lang, cols))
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
    suites = [{"id": "programs", "name": suites[0], "measured": measured(d), "tests": order[0]},
              {"id": "parallel", "name": suites[1], "tests": order[1],
               "measured": f"Apple M3 Ultra, macOS 15.6, {min(m['date'] for m in meta)[:10]}, load {min(loads):.0f}-{max(loads):.0f}, best of {meta[0]['runs']}"}]
    tests = order[0] + order[1]
    start = "Time from start to end of the process" + ("." if table == "compiled" else ", with checking and compiling.")
    src = ["bench/programs.json", "bench/parallel/results"]
    old = " ".join(note for t, (date, note) in OLD.items() if t in par and par[t]["meta"][table]["date"] < date)
    return {"id": id, "name": name, "baseline": "fledge", **({"old": old} if old else {}),
            "languages": [{"id": l[0], "name": l[1], "mode": l[4], "usual": l[5]} for l in langs],
            "suites": suites, "metrics": {
                "cpu": metric(langs, cpu, tests, "s", "run time", "time from start to end" if table == "compiled" else "time from start to end, compiling included", src, [start]),
                "memory": metric(langs, mem, tests, "MB", "peak memory", "most memory in use at one time", src,
                                 [] if table == "compiled" else ["Python and PHP start processes for the parallel programs, which were not measured together, so they have no points there."]),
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


def build():
    compilers, t1 = programs_group("compilers", "Compilers", "compiled", COMPILERS,
                                   ["ten programs", "parallel programs, 28 threads"], PROGRAMS)
    interpreters, t2 = programs_group("interpreters", "Interpreters", "scripting", INTERPRETERS,
                                      ["ten programs and hello", "parallel programs, 28 threads"], PROGRAMS + ["hello"])
    g, t3 = gpu()
    c = compilers["metrics"]
    compilers["metrics"] = {"cpu": c["cpu"], "gpu": g, "memory": c["memory"], "tokens": c["tokens"]}
    interpreters["no_gpu"] = "These languages have no programs for the GPU, so there is nothing to compare."
    for grp, langs in (compilers, COMPILERS), (interpreters, INTERPRETERS):
        show = in_readme(grp["metrics"]["cpu"], langs)
        for l in grp["languages"]:
            l["readme"] = l["id"] in show
        for name, what in (("cpu", "time"), ("memory", "memory")):
            grp["metrics"][name]["same_tests"] = same_tests(grp["metrics"][name], langs, show, what)
    for l in g["languages"]:
        l["readme"] = l["usual"]
    return {"format": 1, "tolerance": TOL, "groups": [compilers, interpreters], "tests": {**t1, **t2, **t3},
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
        for t in OLD:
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


def table(rows, cols, label=lambda n: n, scale=1, noise=None):
    """a marked table; a column without any value is left out, one named "Lua" also takes "Lua 5.5" """
    names = {c: next((k for v in rows.values() for k in v if k == c or re.fullmatch(re.escape(c) + r" \d+\.\d+", k)), None) for c in cols}
    cols = [names[c] for c in cols if names[c]]
    out = ["| | " + " | ".join(cols) + " |", "|---|" + "---:|" * len(cols)]
    for n, v in rows.items():
        tol = max([TOL] + [x for c, x in (noise or {}).get(n, {}).items() if c in cols])
        cells = mark_row([f"{v[c] * scale:.3g}" if v.get(c) is not None else "–" for c in cols], tol=tol)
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
        "size-m3": (table(c["size_kb"], MAIN, label), cap(c)),
        "langs-run-time-m3": (table(c["time_s"], LANGS, label, noise=c.get("noise")), cap(c)),
        "langs-memory-m3": (table(c["memory_mb"], LANGS, label), cap(c)),
        "langs-size-m3": (table(c["size_kb"], LANGS, label), cap(c)),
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
    write(path, between(text, "left out", "".join(f"- {l['what']}: {l['why']}.\n" for l in data["left_out"])))


LABEL = {"cpu": "CPU", "gpu": "GPU", "memory": "Memory", "tokens": "Tokens"}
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
    text = " ".join([*(m["notes"] if notes else []), *([m["same_tests"]] if m.get("same_tests") else []), *([old.replace("*", "\\*")] if old else [])])
    return f"\n{text}\n" if text else ""


def main_readme(data):
    """the only writer of charts into README.md: the CPU chart of each group, the others folded under it"""
    out = []
    for g in data["groups"]:
        out.append(f"### {g['name']}\n\n{INTRO[g['id']]}\n\n" + picture(g, "cpu", g["metrics"]["cpu"]) + under(g["metrics"]["cpu"], False, g.get("old")))
        for name in ("gpu", "memory", "tokens"):
            if name in g["metrics"]:
                m = g["metrics"][name]
                notes = under(m, name == "gpu")
                out.append(f"<details><summary><b>{LABEL[name]}</b>: {m['title']}</summary>\n\n{picture(g, name, m)}{notes}\n</details>\n")
        if g.get("no_gpu"):
            out.append(f"No GPU chart: {g['no_gpu'][0].lower()}{g['no_gpu'][1:]}\n")
    path = os.path.join(ROOT, "README.md")
    write(path, between(open(path, encoding="utf-8").read(), "summary", "\n" + "\n".join(out) + "\n"))


def main():
    import charts
    data = build()
    write(os.path.join(HERE, "summary.json"), dump(data) + "\n")
    draw(data)
    bench_readme(data)
    charts.charts_in(os.path.join(HERE, "README.md"))
    main_readme(data)
