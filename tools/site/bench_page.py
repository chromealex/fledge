"""The /bench page of the website: two line charts (compilers, interpreters) with a tab for each metric (cpu, gpu,
memory, tokens, compile). Every number comes from bench/summary.json when the site is built. The SVG is made here, so the page also
works without JavaScript (all charts below each other, all lines shown, tables); tools/site/bench.js adds the tabs,
switching lines on and off, and the tooltip."""
import html
import json
import math

# Order and names of the tabs. There is a tab for each metric that bench/summary.json has, also for ones not named here.
NAMES = {"cpu": ("CPU", "Run time"), "gpu": ("GPU", "GPU time"), "memory": ("Memory", "Peak memory"), "tokens": ("Tokens", "Source size"), "compile": ("Compile", "Compile time")}
SAME_TAB = {"gpu_compile": "gpu", "compile_debug": "compile"}  # a further chart in the tab of another metric
H, TOP, BOTTOM, AXIS, GAP, PAD = 330, 26, 110, 72, 28, 18  # plot height, space above, room for the test names, width of the y axis, space between suites and before the first test
FIRST = 6  # languages switched on at first
esc = html.escape
SHAPES = [  # markers about 9 px wide; a ninth language takes the colours again with dashed lines and the next shape
    "M-4.5,0a4.5,4.5 0 1,0 9,0a4.5,4.5 0 1,0 -9,0z", "M-4,-4h8v8h-8z", "M0,-5.2L5,4H-5z", "M0,-5.6L5.6,0L0,5.6L-5.6,0z",
    "M0,5.2L5,-4H-5z", "M-5,-1.6h3.4v-3.4h3.2v3.4h3.4v3.2h-3.4v3.4h-3.2v-3.4h-3.4z", "M-5.5,-2.6h11v5.2h-11z"]


def fmt(v, unit):
    """A raw value with its unit, three digits that count."""
    if unit in ("s", "ms"):
        ms = v * 1000 if unit == "s" else v
        v, unit = (ms / 1000, "s") if ms >= 1000 else (ms, "ms") if ms >= 1 else (ms * 1000, "µs")
    n = f"{v:,.0f}" if v >= 100 or v == int(v) else f"{v:.3g}"
    return f"{n} {unit}".strip()


def ticks(vals):
    """(log scale?, low, high, ticks)"""
    lo, hi = min(vals), max(vals)
    if hi / lo < 12:
        step = 10 ** math.floor(math.log10(hi / 4))
        step = next(step * k for k in (1, 2, 5, 10) if hi / (step * k) <= 6)
        n = math.ceil(hi / step)
        return False, 0, n * step, [i * step for i in range(n + 1)]
    a, b = math.log10(lo), math.log10(hi)
    muls = (1, 2, 5) if b - a < 2.2 else (1, 3) if b - a < 3 else (1,)
    every = [m * 10.0 ** e for e in range(math.floor(a) - 1, math.ceil(b) + 1) for m in muls]
    low = max([t for t in every if t <= lo * 1.0001] or [lo])
    high = min([t for t in every if t >= hi * 0.9999] or [hi])
    return True, low, high, [t for t in every if low <= t <= high]


def colours(group):
    """Language -> its number, which gives colour and marker: the same one in every chart of the group. The GPU
    charts have languages of their own, which count from 1 in the order they come (0 is Fledge)."""
    num = {l["id"]: i for i, l in enumerate(group["languages"])}
    own = {}
    for m in group["metrics"].values():
        for l in m.get("languages") or []:
            if l["id"] not in num:
                own.setdefault(l["id"], len(own) + 1)
    return {**num, **own}


def round_trip_cpu(group):
    cpu = group.get("process_ms")
    if not cpu:
        return ""
    rows = []
    for lang in sorted(group["languages"], key=lambda lang: cpu[lang["id"]]["median"]):
        times = cpu[lang["id"]]
        cells = "".join(f'<td class="num">{times[k]:.2f}</td>' for k in ("min", "median", "max"))
        rows.append(f'<tr><th scope="row">{esc(lang["name"])}</th>{cells}</tr>')
    return ('<h3 id="rtt-process">Round trip · Process CPU time</h3>'
            '<p>Each run covers all eight profiles. Times include startup and sorting. '
            'The median uses the sum of user and system CPU time per process, excluding the warm-up.</p>'
            '<div class="table"><table id="rtt-cpu-ms"><thead><tr><th scope="col">Language</th>'
            '<th class="num" scope="col">Min (ms)</th><th class="num" scope="col">Median (ms)</th>'
            '<th class="num" scope="col">Max (ms)</th></tr></thead>'
            f'<tbody>{"".join(rows)}</tbody></table></div>')


def thread_tables(group, langs, link):
    """Keep the original times at every worker count beside the 28-thread chart."""
    out = []
    for name, run in group.get("thread_runs", {}).items():
        times = run["seconds"]
        counts = sorted({n for row in times.values() for n in row}, key=int)
        if not counts:
            continue
        old = " · earlier Fledge build" if name in group.get("old_tests", []) else ""
        src = esc(link(f"bench/parallel/results/{name}.json"))
        title = f'{esc(name)} · {esc(run["date"])}{old}'
        updates = "".join(f'<p class="src-line">{esc(note)}</p>' for note in run.get("updates", []))
        cols = "".join(f'<th class="num" scope="col">{int(n)}</th>' for n in counts)
        rows = []
        for _, lang in langs:
            values = times.get(lang["id"])
            if not values:
                continue
            cells = "".join(f'<td class="num">{esc(fmt(values[n], "s")) if values.get(n) else "–"}</td>' for n in counts)
            rows.append(f'<tr><th scope="row">{esc(lang["name"])}</th>{cells}</tr>')
        out.append(f'<details id="{esc(group["id"])}-threads-{esc(name)}"><summary>{title}</summary>{updates}'
                   f'<div class="table"><table><thead><tr><th scope="col">Workers</th>{cols}</tr></thead>'
                   f'<tbody>{"".join(rows)}</tbody></table></div><a href="{src}">Source data</a></details>')
    if not out:
        return ""
    return '<h4>Run time by worker count</h4>' + "".join(out)


def chart(group, key, heading, tests, link):
    """One chart with its legend and table; link(path) gives the address of a file on GitHub."""
    m = group["metrics"].get(key)
    gid = f'{group["id"]}-{key}'
    head = f'<h3 id="{gid}">{esc(heading)}</h3>'
    if not m:
        why = group.get(f"no_{key}")
        return f'<section class="chart">{head}<p class="note">{esc(why or "Not measured yet.")}</p></section>'
    ids, unit, series, base = m["tests"], m["unit"], m["series"], group["baseline"]
    num = colours(group)
    langs = [(num[l["id"]], l) for l in m.get("languages") or group["languages"] if l["id"] in series]
    suites = [[t for t in s["tests"] if t in ids] for s in m.get("suites") or group["suites"]]
    suite_of = {t: k for k, s in enumerate(suites) for t in s}
    log, lo, hi, tk = ticks([v for _, l in langs for v in series[l["id"]] if v])
    # Public labels include the size of the input. Leave room for the first rotated label.
    pad = 90 if "mode" in group else PAD
    step = max(44, min(150, (866 - pad - GAP * (len(suites) - 1)) / len(ids)))
    xs = [round(pad + step * (k + 0.5) + GAP * suite_of.get(t, 0), 1) for k, t in enumerate(ids)]
    w = round(xs[-1] + step / 2)
    y = lambda v: round(TOP + H * (1 - ((math.log(v / lo) / math.log(hi / lo)) if log else (v - lo) / (hi - lo))), 1)
    full = TOP + H + BOTTOM
    grid = "".join(f'<line x1="0" x2="{w}" y1="{y(t)}" y2="{y(t)}"/>' for t in tk)
    axis = "".join(f'<text x="{AXIS - 8}" y="{y(t)}" dy=".32em" text-anchor="end">{esc(fmt(t, unit if unit != "tokens" else "")) if t else 0}</text>' for t in tk)
    cut = lambda s: s if len(s) <= 22 else s[:21] + "…"
    labels = "".join(f'<text transform="translate({xs[k] + 4},{TOP + H + 16}) rotate(-40)" text-anchor="end">{esc(cut(tests[t]["name"]))}<title>{esc(tests[t]["name"])}</title></text>' for k, t in enumerate(ids))
    names = [s["name"] for s in m.get("suites") or group["suites"]]
    for k, s in enumerate(suites):
        if s:
            labels += f'<text class="suite" x="{xs[ids.index(s[0])] - step / 2 + 4:.0f}" y="12">{esc(names[k])}</text>'
    lines, legend = [], []
    for i, l in langs:
        n, vals = l["id"], series[l["id"]]
        d, marks, before = "", "", None  # a missing test is a gap in the line, and so is the step to the next suite
        for k, v in enumerate(vals):
            if not v:
                before = None
                continue
            here = suite_of.get(ids[k], 0)
            d += f'{"L" if before == here else "M"}{xs[k]},{y(v)}'
            before = here
        shape = SHAPES[(i + i // 8) % len(SHAPES)]
        marks = "".join(f'<path d="{shape}" transform="translate({xs[k]},{y(v)})"/>' for k, v in enumerate(vals) if v)
        css = f's{i % 8 + 1}{" dash" if i >= 8 else ""}{" fledge" if n == base else ""}'
        lines.append((n == base, f'<g class="line {css}" data-id="{esc(n)}"><path class="l" d="{d}"/><g class="m">{marks}</g></g>'))
        avg = m["average"].get(n)
        say = f"{avg['tests']} tests" if n == base and avg else f"{avg['ratio']:.2f}× Fledge, {avg['tests']} tests" if avg else "no test shared with Fledge"
        on = n == base or len([1 for _, x in langs[:[x["id"] for _, x in langs].index(n)] if x.get("readme")]) < FIRST and l.get("readme")
        legend.append(f'<li><button type="button" class="{css}" data-id="{esc(n)}" data-on="{int(bool(on))}" aria-pressed="true" title="{esc(l.get("mode") or "")}" disabled><svg width="26" height="12" viewBox="-13 -6 26 12" aria-hidden="true"><path class="l" d="M-13,0H13"/><path class="m" d="{shape}"/></svg><span><b>{esc(l["name"])}</b> <span class="avg">{esc(say)}</span></span></button></li>')
    lines = "".join(s for _, s in sorted(lines, key=lambda t: t[0]))  # Fledge on top
    def number(v):
        return f"{v:,.2f} ms" if group["id"] == "pipe" else fmt(v, unit)
    cell = lambda v: f'<td class="num">{esc(number(v)) if v is not None else "–"}</td>'
    def test(t):
        t = tests[t]
        a = f'<a href="{esc(link(t["source"]))}">{esc(t["name"])}</a>' if t.get("source") else esc(t["name"])
        return a + (f'<br><span class="avg">{esc(t["what"])}</span>' if t.get("what") else "")
    rows = "".join(f'<tr><th scope="row">{test(t)}</th>' + "".join(cell(series[l["id"]][k]) for _, l in langs) + "</tr>" for k, t in enumerate(ids))
    measured = "" if key == "tokens" else " ".join(f'{s["name"][0].upper() + s["name"][1:]}: {s["measured"]}.' for s, has in zip(m.get("suites") or group["suites"], suites) if has)
    source = ", ".join(f'<a href="{esc(link(s))}">{esc(s)}</a>' for s in m["source"])
    runs = group.get("thread_runs", {}) if key == "cpu" else {}
    dates = [runs.get(t, {}).get("date") or tests[t].get("date") for t in ids]
    old = [t in group.get("old_tests", []) and key in ("cpu", "memory") for t in ids]
    warning = ""
    if any(old):
        labels_old = ", ".join(esc(t) for t, flagged in zip(ids, old) if flagged)
        warning = f'<p class="note history">Earlier Fledge build · {labels_old}</p>'
    data = {"dates": dates, "old": old, "base": base, "tests": [tests[t]["name"] for t in ids], "x": xs,
            "lines": [{"id": l["id"], "name": l["name"], "css": f"s{i % 8 + 1}", "text": [number(v) if v is not None else None for v in series[l["id"]]], "v": series[l["id"]]} for i, l in langs]}
    blob = json.dumps(data, ensure_ascii=False).replace("</", "<\\/")
    return f"""<section class="chart" data-chart="{gid}">{head}
<p class="axis-name">{esc(m["title"][0].upper() + m["title"][1:])} ({esc(m["axis"])}), {"log scale, " if log else ""}lower is better</p>{warning}
<div class="plot"><div class="scroll" tabindex="0" role="group" aria-label="{esc(group["name"])}: {esc(m["title"])} of {len(ids)} tests. Arrow keys go through the tests; the table below has every value.">
<svg class="yaxis" width="{AXIS}" height="{full}" aria-hidden="true">{axis}</svg><svg class="area" width="{w}" height="{full}" aria-hidden="true"><g class="grid">{grid}</g><line class="cross" y1="{TOP}" y2="{TOP + H}" visibility="hidden"/><g class="xaxis">{labels}</g>{lines}</svg>
</div><div class="tip" hidden></div></div>
<ul class="legend" aria-label="Languages, with the average relative to Fledge">{"".join(legend)}<li><button type="button" class="all" hidden>Show all</button></li></ul>
<p class="src-line">{esc(" ".join(x for x in [measured, m.get("same_tests") or ""] + m["notes"] if x))} Data and tables: {source}.</p>
<details><summary>Table of the values</summary><div class="table"><table><thead><tr><th scope="col">Test</th>{"".join(f'<th scope="col" class="num">{esc(l["name"])}</th>' for _, l in langs)}</tr></thead><tbody>{rows}</tbody></table></div></details>
{thread_tables(group, langs, link) if runs else ""}
{repeat_table(group, link) if key == "time" and "mode" in group else ""}
<script type="application/json">{blob}</script>
</section>"""


def repeat_table(group, link):
    """Show the slower repeats too, without changing how the chart is scored."""
    bodies = []
    show_cpu = any("cpu_ms" in r for t in group["tests"].values() for r in t.get("repeats", {}).values())
    for test in group["tests"].values():
        times = test.get("repeats")
        if not times:
            continue
        order = "interleaved rounds" if test["interleaved"] else "one program at a time"
        src = esc(link(test["source"]))
        rows = [f'<tr><th scope="rowgroup" colspan="{6 if show_cpu else 5}"><a href="{src}">{esc(test["name"])}</a> · {order}</th></tr>']
        for name, r in sorted(times.items(), key=lambda item: item[1]["median"]):
            cells = "".join(f'<td class="num">{1000 * r[k]:,.2f}</td>' for k in ("low", "median", "high"))
            if show_cpu:
                cpu = format(r["cpu_ms"], ",.2f") if "cpu_ms" in r else "—"
                cells += f'<td class="num repeat-cpu">{cpu}</td>'
            rows.append(f'<tr><th scope="row">{esc(name)}</th><td class="num">{r["count"]}</td>{cells}</tr>')
        bodies.append("<tbody>" + "".join(rows) + "</tbody>")
    if not bodies:
        return ""
    cpu_header = '<th scope="col" class="num">Median CPU</th>' if show_cpu else ""
    cpu_note = 'Median CPU adds user and system time for each run. A dash means CPU was not recorded. ' if show_cpu else ""
    return ('<details class="repeat-times"><summary>Run times across repeats</summary>'
            '<p>Times in milliseconds, sorted by median within each task. The chart uses the fastest run. '
            f'{cpu_note}Open a task to see its individual samples.</p><div class="table"><table><thead><tr>'
            '<th scope="col">Program</th><th scope="col" class="num">Runs</th><th scope="col" class="num">Fastest</th>'
            f'<th scope="col" class="num">Median</th><th scope="col" class="num">Slowest</th>{cpu_header}</tr></thead>'
            + "".join(bodies) + "</table></div></details>")


def public_panel(summary, link):
    """Compare only implementations of the same suite at the same input size."""
    out = ['<section id="public" class="panel"><h2>Public suites</h2>',
           '<p>Compare elapsed time, peak memory and, where recorded, process CPU time. Each row scores run time against the fastest '
           'other language on each task. Missing results do not count. The ports can use different algorithms. '
           'Input sizes can differ between the compiled and interpreter tables. '
           'Select a point to see its input and measurement date.</p>',
           '<p class="note">Preliminary measurements on a shared Mac. The December 18 clock could be off by '
           '50–120 ms per run. Translated Ruby runs are omitted. '
           f'<a href="{esc(link("bench/public/README.md"))}">Sources and porting rules</a></p>']
    for mode, heading in [("compiled", "Compiled · Fledge release"), ("interp", "Interpreters · Fledge interp")]:
        out.append(f'<h3>{heading}</h3>')
        for g in summary["public"]:
            if g["mode"] != mode:
                continue
            score = g["metrics"]["time"]["score"]
            label = " · ".join(f"{score[k]} {one if score[k] == 1 else k}"
                               for k, one in [("wins", "win"), ("ties", "tie"), ("losses", "loss")])
            plots = "".join(chart(g, key, title, g["tests"], link)
                            for key, title in [("time", "Run time"), ("process", "Median CPU time"),
                                               ("memory", "Peak memory")] if key in g["metrics"])
            if any(t.get("source") for t in g["tests"].values()):
                plots = ('<p class="note">Linked task names in the tables open every run, including slower samples. '
                         'The charts show the lowest time and lowest peak memory separately.</p>') + plots
            out.append(f'<details class="suite-results"><summary><strong>{esc(g["name"])}</strong>'
                       f'<span>{label}</span></summary>{plots}</details>')
    return "".join(out) + "</section>"


def page(summary, link, tables):
    """The body of the page; tables: address of the page with all tables."""
    found = {k: m for g in summary["groups"] for k, m in g["metrics"].items() if k not in SAME_TAB or SAME_TAB[k] not in g["metrics"]}
    found = {SAME_TAB.get(k, k): m for k, m in found.items()}
    names = [(k, *NAMES.get(k, (k.capitalize(), found[k]["title"][0].upper() + found[k]["title"][1:]))) for k in [*(k for k in NAMES if k in found), *(k for k in found if k not in NAMES)]]
    tabs = "".join(f'<a id="tab-{k}" href="#{k}" aria-controls="{k}">{t}</a>' for k, t, _ in names)
    out = []
    for k, _, title in names:
        charts = ""
        for g in summary["groups"]:
            here = [x for x in g["metrics"] if SAME_TAB.get(x, x) == k]
            here.sort(key=lambda x: x in SAME_TAB)
            for x in here or [k]:
                t = g["metrics"][x]["title"] if len(here) > 1 else ""
                charts += chart(g, x, g["name"] + (f": {t}" if t else ""), summary["tests"], link) + "\n"
        out.append(f'<section class="panel" id="{k}"><h2 id="h-{k}">{title}</h2>\n{charts}\n</section>')
    if "channels" in summary:
        g = summary["channels"]
        tabs += '<a id="tab-channels" href="#channels" aria-controls="channels">Channels</a>'
        plots = "".join(chart(g, key, heading, g["tests"], link)
                        for key, heading in [("wall", "Pipe · Elapsed time"), ("process", "Pipe · Process CPU time")])
        programs = [("Fledge", "fledge/pipe.fdg"), ("Go", "go/pipe.go"), ("Rust", "rust/src/bin/pipe.rs"),
                    ("C", "c/pipe.c"), ("C++", "cpp/pipe.cpp")]
        def source_links(items):
            return " · ".join(f'<a href="{esc(link("bench/parallel/" + path))}">{name}</a>' for name, path in items)
        sources = source_links(programs)
        probes = source_links([("Fledge", "channel_latency.fdg"), ("Go", "go/channel_latency.go"),
                               ("Rust", "rust/src/bin/channel_latency.rs"), ("C", "c/channel_latency.c"),
                               ("C++", "cpp/channel_latency.cpp")])
        latency = summary["latency"]
        rtt = chart(latency, "p99", "Round trip · p99 latency", latency["tests"], link)
        out.append(f'<section class="panel" id="channels"><h2>Channels</h2>'
                   '<p>One producer sends messages to a pool of workers. Each worker mixes a number 100 times '
                   'and sends it to one collector. Every run must match the same checksum. '
                   'Elapsed time measures how long the run takes. CPU time adds the work of all threads.</p>'
                   f'<p>Source code · {sources}</p>{plots}'
                   '<p>For latency, one sender times a batch from the first send until the receiver confirms every message. '
                   'The 99th percentile is the time by which 99% of batches have completed. '
                   'Labels show queue capacity × messages per batch.</p>'
                   '<p class="note">Preliminary results. A separate '
                   '<a href="https://github.com/chromealex/fledge/blob/40a8f626b9c3c48a64fa20ceff22bc347e43ed78/bench/parallel/channel-latency.json">run under heavy load</a> '
                   'used an earlier build. Other builds can delay the thread that receives a message.</p>'
                   f'<p>Latency source code · {probes}</p>{rtt}{round_trip_cpu(latency)}</section>')
    if summary.get("public"):
        tabs += '<a id="tab-public" href="#public" aria-controls="public">Public suites</a>'
        out.append(public_panel(summary, link))
    left = "".join(f"<li><strong>{esc(x['what'])}:</strong> {esc(x['why'])}</li>" for x in summary.get("left_out", []))
    return f"""<h1>Benchmarks</h1>
<p>Fledge and other languages on the same programs, losses included. Lower is better everywhere. The number beside a language is its average relative to Fledge: the geometric mean over the tests that both have, with ties within {summary["tolerance"]:.0%} counted as equal; 2× means twice as much as Fledge, below 1× that Fledge loses. <a href="{esc(tables)}">All benchmark tables</a>.</p>
<nav class="tabs" aria-label="What is measured">{tabs}</nav>
{"".join(out)}
<h2>Not in these charts</h2>
<ul>{left}</ul>
"""
