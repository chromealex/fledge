#!/usr/bin/env python3
"""Puts the tables of results.md into README.md here (after <!-- results -->) and a short part of them into the
Shaders section of the main README (between <!-- real shaders --> and <!-- /real shaders -->): GPU time at the
larger size, compile time and tokens. Then run bench/marks.py and bench/charts.py on both files."""
import json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "bench"))
from marks import mark_row  # noqa: E402

res = open(os.path.join(HERE, "results.md")).read()
readme = os.path.join(HERE, "README.md")
s = open(readme).read()
s = s[: s.index("<!-- results -->") + len("<!-- results -->")] + "\n\n" + res.rstrip() + "\n"
open(readme, "w").write(s)

d = json.load(open(os.path.join(HERE, "results.json")))
cap = re.search(r'caption="([^"]*)"', res).group(1)

errors = dict(d.get("errors", ()))


def table(title, chart, unit, rows, cols, fmt):
    if not rows:
        return f"#### {title}\n\nNot measured yet for the current ports.\n"
    out = [f"#### {title}\n", f'<!-- chart: {chart} unit="{unit}" title="{title}" caption="{cap}" -->']
    out.append("| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols))
    for name, vals in rows:
        cells = mark_row([fmt.format(vals[c]) + "†" * (not errors.get(name, {}).get(c, {"ok": True})["ok"]) if c in vals else "–" for c in cols])
        out.append(f"| {name} | " + " | ".join(cells) + " |")
    return "\n".join(out) + "\n"


# the larger size of each shader: the last row of its name
big = {}
for name, vals in d["gpu"]:
    big[name.split(" ")[0]] = (name, vals)
cols = ["fledge", "fledge via SPIR-V", "original", "hlsl", "slang", "slang via SPIR-V", "rust-gpu"]
part = [
    "<!-- real shaders -->",
    "### Real shaders\n",
    "Fourteen well-known open-source shaders (Sascha Willems' Vulkan samples, the Khronos glTF renderer, AMD "
    "FidelityFX CAS and FSR 1, Bevy's bloom, tonemapping and TAA, a GPU prefix sum) ported to Fledge, Slang and Rust (rust-gpu) and run on "
    "Metal against the originals, which reach Metal through SPIR-V and SPIRV-Cross. Every port's output matches "
    "its original's, except `taa` at 4K in Slang through SPIR-V and rust-gpu, just past the tolerance. The ports "
    "were corrected on 2026-12-19 to take exactly the original's steps, so the GPU and compile times are to be measured again. Sources, licences, method and all tables: [bench/shaders/real](bench/shaders/real/README.md).\n",
    table("real shaders: GPU time at 4K (compute: the larger size), ms", "real-shaders-gpu-time-big", " ms",
          list(big.values()), cols, "{:.3g}"),
    table("real shaders: compile time, ms", "real-shaders-compile-time-main", " ms", d["comp"], cols, "{:.1f}"),
    table("real shaders: source, tokens (o200k_base)", "real-shaders-tokens-main", "", d["toks"],
          ["fledge", "original", "hlsl", "slang", "rust-gpu"], "{:.0f}"),
    "<!-- /real shaders -->",
]
main = os.path.join(ROOT, "README.md")
m = open(main).read()
block = "\n".join(part)
if "<!-- real shaders -->" in m:
    m = re.sub(r"<!-- real shaders -->.*?<!-- /real shaders -->", lambda _: block, m, flags=re.S)
else:
    i = m.index("\n## ", m.index("\n## Shaders"))
    m = m[:i] + "\n\n" + block + "\n" + m[i:]
open(main, "w").write(m)
