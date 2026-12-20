#!/usr/bin/env python3
"""Bar charts as SVG for the benchmark tables, in plain Python (no dependencies).

One chart per table: a group of horizontal bars per row, each bar the value relative to the best of its row
(1.0x = best), so programs of very different sizes share one axis. The value itself is written at the end of
the bar. Fledge is orange, the other languages muted, each language the same colour in every chart.
Readable on light and dark GitHub themes (transparent background, colours of text from prefers-color-scheme).

As a library: svg(title, rows, cols, unit, caption, higher_better) returns the SVG text.
As a command:  bench/charts.py FILE.md ...   for every table with a line <!-- chart: NAME --> above it,
writes bench/charts/NAME.svg and puts ![...](bench/charts/NAME.svg) above the table (once). Run it after
bench/marks.py, or after editing numbers by hand.
Without arguments: everything that is made from the data files: bench/summary.json, the summary charts and the block of
README.md that shows them, and the tables of the ten programs in bench/README.md (bench/summary.py).
"""
import html, os, re, sys
import marks

HERE = os.path.dirname(os.path.abspath(__file__))
FLEDGE = "#f76707"
COLOURS = [  # name pattern (lower case) -> colour; first match wins
    ("fledge release, hand-written", "#d9480f"), ("fledge fast, hand-written", "#e8590c"), ("fledge, hand-written", "#d9480f"),
    ("fledge --release, 1 thread", "#ffa94d"), ("1 thread", "#ffa94d"),
    ("fledge fast", "#ffc078"), ("fledge interp", "#ffd8a8"), ("fledge", FLEDGE),
    ("rust", "#9c7b6b"), ("c++", "#5f9e8f"), ("asm arm opt", "#9a8ac9"), ("asm arm", "#b8aee0"),
    ("asm x86", "#a0a4ab"), ("asm", "#a0a4ab"), ("python", "#c9b458"), ("node", "#7fa36b"), ("go", "#6aa6c0"),
    ("pypy", "#e3d38f"), ("bun", "#d1a3b5"), ("deno", "#55707d"), ("php jit", "#b3b9dd"), ("php", "#7d86b8"),
    ("c# aot", "#a991d4"), ("c#", "#7a5cad"), ("java", "#c99a2e"), ("kotlin", "#d07fb0"), ("swift", "#c4473a"),
    ("zig fast", "#b8cc85"), ("zig", "#8aa54a"),
    ("ruby", "#b5656b"), ("luajit", "#93a3c8"), ("lua", "#4b5d8f"),
    ("c", "#6c86c4"),
]
SPARE = ["#8e9aaf", "#b5838d", "#6d9886", "#a68a64", "#7b8cde"]

def colour(name, i):
    n = name.lower()
    for k, c in COLOURS:
        if n == k or n.startswith(k + " ") or (len(k) > 2 and k in n):
            return c
    return SPARE[i % len(SPARE)]

def fmt(v):
    return f"{v:.0f}" if abs(v) >= 100 else f"{v:.3g}"

def svg(title, rows, cols, unit="", caption="", higher_better=False):
    """rows: [(row name, {col: value})]; cols: column names in order. Missing values are left out."""
    cols = [c for c in cols if any(c in v for _, v in rows)]
    bar, gap, label_w, plot_w, right = 13, 3, 170, 440, 90
    legend_h = 22 * ((len(cols) + 3) // 4)
    top = 46 + legend_h
    group = len(cols) * (bar + gap) + 14
    height = top + group * len(rows) + 50
    width = label_w + plot_w + right
    ratios = []
    for _, v in rows:
        have = [x for x in v.values() if x and x > 0]
        if have:
            best = max(have) if higher_better else min(have)
            ratios += [(best / x if higher_better else x / best) for x in have]
    hi = max(ratios + [1.0])
    hi = min(hi, 8.0)  # bars beyond 8x are cut, their value is still written
    o = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" '
         f'font-family="-apple-system,Segoe UI,Helvetica,Arial,sans-serif" font-size="12">',
         # one grey that reads on GitHub's light and dark pages: an <img> does not always get the page's theme
         "<style>text{fill:#7d8590}.t{fill:#7d8590;font-weight:600}.ax{stroke:#7d8590;stroke-opacity:.35}</style>",
         f'<text class="t" x="0" y="18" font-size="15">{html.escape(title)}</text>',
         f'<text class="m" x="0" y="36">{"higher" if higher_better else "lower"} is better · bars relative to the best of each row (1x)</text>']
    for i, c in enumerate(cols):
        x, y = (i % 4) * 175, 50 + 22 * (i // 4)
        o.append(f'<rect x="{x}" y="{y}" width="12" height="12" rx="2" fill="{colour(c, i)}"/>'
                 f'<text x="{x + 18}" y="{y + 10}">{html.escape(c)}</text>')
    for k in range(0, int(hi) + 1):
        x = label_w + plot_w * k / hi
        o.append(f'<line class="ax" x1="{x:.1f}" y1="{top - 4}" x2="{x:.1f}" y2="{height - 42}"/>'
                 f'<text class="m" x="{x:.1f}" y="{height - 28}" text-anchor="middle">{k}x</text>')
    for r, (name, v) in enumerate(rows):
        y0 = top + r * group
        have = [x for x in v.values() if x and x > 0]
        best = (max(have) if higher_better else min(have)) if have else 1
        o.append(f'<text x="{label_w - 10}" y="{y0 + group / 2 - 2:.1f}" text-anchor="end" font-weight="600">{html.escape(name)}</text>')
        for i, c in enumerate(cols):
            if c not in v or not v[c] or v[c] <= 0:
                continue
            ratio = best / v[c] if higher_better else v[c] / best
            w = max(2.0, plot_w * min(ratio, hi) / hi)
            y = y0 + i * (bar + gap)
            weight = ' font-weight="600"' if marks.ties(v[c], best, marks.TOL, higher_better) else ""
            o.append(f'<rect x="{label_w}" y="{y}" width="{w:.1f}" height="{bar}" rx="2" fill="{colour(c, i)}"/>'
                     f'<text x="{label_w + w + 5:.1f}" y="{y + bar - 2}"{weight}>{fmt(v[c])}{unit}</text>')
    if caption:
        o.append(f'<text class="m" x="{width}" y="{height - 6}" text-anchor="end" font-size="10">{html.escape(caption)}</text>')
    o.append("</svg>\n")
    return "\n".join(o)

def number(cell):
    try:
        return float(re.sub(r"[🟢🔴*,]", "", cell).strip())
    except ValueError:
        return None

def charts_in(path):
    """Charts for the tables of a markdown file that have <!-- chart: NAME [unit=" s"] [higher] --> above them."""
    lines = open(path, encoding="utf-8").read().split("\n")
    out, i = [], 0
    while i < len(lines):
        m = re.match(r'<!-- chart: (\S+)(.*)-->', lines[i].strip())
        out.append(lines[i])
        if not m:
            i += 1
            continue
        name, opts = m.group(1), m.group(2)
        unit = (re.search(r'unit="([^"]*)"', opts) or [None, ""])[1]
        title = (re.search(r'title="([^"]*)"', opts) or [None, name])[1]
        caption = (re.search(r'caption="([^"]*)"', opts) or [None, ""])[1]
        j = i + 1
        if j < len(lines) and lines[j].startswith("![") and f"charts/{name}.svg" in lines[j]:
            j += 1  # the old image line: written again below
        while j < len(lines) and not lines[j].startswith("|"):
            j += 1
        higher = marks.direction(opts, lines[j - 1])
        k = j
        while k < len(lines) and lines[k].startswith("|"):
            k += 1
        table = [l.strip().strip("|").split("|") for l in lines[j:k]]
        cols = [c.strip() for c in table[0][1:]]
        rows = []
        for t in table[2:]:
            label = re.sub(r"\*", "", t[0]).strip()
            if label.lower() == "total":
                continue
            rows.append((label, {c: n for c, n in zip(cols, map(number, t[1:])) if n is not None}))
        os.makedirs(os.path.join(HERE, "charts"), exist_ok=True)
        open(os.path.join(HERE, "charts", name + ".svg"), "w", encoding="utf-8", newline="\n").write(svg(title, rows, cols, unit, caption, higher))
        rel = os.path.relpath(os.path.join(HERE, "charts", name + ".svg"), os.path.dirname(os.path.abspath(path))).replace(os.sep, "/")
        out += [f"![{title}]({rel})", ""] + [l for l in lines[i + 1:j] if not (l.startswith("![") and f"charts/{name}.svg" in l)]
        i = j
    text = "\n".join(out)
    text = re.sub(r"(\!\[[^\n]*\]\([^\n]*charts/[^\n]*\.svg\)\n)\n+", r"\1\n", text)
    open(path, "w", encoding="utf-8", newline="\n").write(text)

if __name__ == "__main__":
    if not sys.argv[1:]:
        import summary
        summary.main()
    for p in sys.argv[1:]:
        charts_in(p)
