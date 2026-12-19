"""Speedup curves as SVG: one line per language, x = threads, y = time at 1 thread / time at x threads of the same
language (for requests per second: value at x / value at 1). The dashed diagonal is a perfect speedup. Colours and
style as bench/charts.py (Fledge orange, the same colour per language in every chart, light and dark themes).
"""
import html, os, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from charts import colour  # noqa: E402


def write(path, title, series, xs, caption="", higher=False):
    """series: {name: {threads: value}}; a series without a value at 1 thread is drawn from its first value"""
    W, H, left, right, top, bottom = 640, 380, 50, 150, 40, 50
    pw, ph = W - left - right, H - top - bottom
    lines = {}
    for name, v in series.items():
        base = v.get(xs[0])
        if not base:
            continue
        pts = [(x, (v[x] / base if higher else base / v[x])) for x in xs if v.get(x)]
        if len(pts) > 1:
            lines[name] = pts
    ymax = max([xs[-1] / xs[0] * 0 + 4] + [y for p in lines.values() for _, y in p])
    ymax = min(max(ymax, 4), xs[-1])
    sx = lambda x: left + pw * (x - xs[0]) / (xs[-1] - xs[0])
    sy = lambda y: top + ph * (1 - min(y, ymax) / ymax)
    o = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}" '
         f'font-family="-apple-system,Segoe UI,Helvetica,Arial,sans-serif" font-size="12">',
         "<style>text{fill:#7d8590}.t{fill:#7d8590;font-weight:600}.ax{stroke:#7d8590;stroke-opacity:.35}</style>",
         f'<text class="t" x="{left}" y="22" font-size="14">{html.escape(title)}</text>']
    for x in xs:
        o.append(f'<line class="ax" x1="{sx(x):.1f}" y1="{top}" x2="{sx(x):.1f}" y2="{top + ph}"/>')
        o.append(f'<text x="{sx(x):.1f}" y="{top + ph + 16}" text-anchor="middle">{x}</text>')
    step = 1 if ymax <= 8 else 2 if ymax <= 16 else 4
    y = 0
    while y <= ymax + 1e-9:
        o.append(f'<line class="ax" x1="{left}" y1="{sy(y):.1f}" x2="{left + pw}" y2="{sy(y):.1f}"/>')
        o.append(f'<text x="{left - 6}" y="{sy(y) + 4:.1f}" text-anchor="end">{y}x</text>')
        y += step
    o.append(f'<text x="{left + pw / 2}" y="{H - 14}" text-anchor="middle">threads</text>')
    o.append(f'<line x1="{sx(xs[0]):.1f}" y1="{sy(1):.1f}" x2="{sx(min(xs[-1], ymax)):.1f}" y2="{sy(min(xs[-1], ymax)):.1f}" '
             'stroke="#7d8590" stroke-opacity=".5" stroke-dasharray="4 4"/>')
    ends = []
    for i, (name, pts) in enumerate(lines.items()):
        c = colour(name, i)
        w = 3 if name.lower().startswith("fledge") else 1.6
        d = " ".join(f"{sx(x):.1f},{sy(y):.1f}" for x, y in pts)
        o.append(f'<polyline points="{d}" fill="none" stroke="{c}" stroke-width="{w}"/>')
        for x, y in pts:
            o.append(f'<circle cx="{sx(x):.1f}" cy="{sy(y):.1f}" r="2.5" fill="{c}"/>')
        ends.append((sy(pts[-1][1]), name, c, pts[-1][1]))
    ends.sort()
    last = -1e9
    for y, name, c, v in ends:  # labels at the right, pushed apart
        y = max(y, last + 13)
        last = y
        o.append(f'<text x="{left + pw + 8}" y="{y + 4:.1f}" fill="{c}" style="fill:{c}">{html.escape(name)} {v:.1f}x</text>')
    if caption:
        o.append(f'<text x="{left}" y="{H - 2}" font-size="10">{html.escape(caption)}</text>')
    o.append("</svg>")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write("\n".join(o) + "\n")
