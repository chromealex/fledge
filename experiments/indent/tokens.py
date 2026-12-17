#!/usr/bin/env python3
"""Token counts of every Fledge file in the repo and the big program, braces vs indentation.

  NODE_PATH=/path/to/node_modules python3 experiments/indent/tokens.py
Writes experiments/indent/tokens.json and experiments/indent/tokens.md (per file).
Files are counted as they are, with comments: that is what an agent reads and writes.
"""
import glob
import json
import os
import statistics
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import convert  # noqa: E402

VARIANTS = [  # name, colon, indent
    ("braces 4", None, "4"), ("braces 2", None, "2"), ("braces tab", None, "tab"),
    ("indent 4", False, "4"), ("indent 2", False, "2"), ("indent tab", False, "tab"),
    ("indent: 4", True, "4"),
]


def files():
    pats = ["tests/**/*.fdg", "bench/*/*.fdg", "bench/modules/**/*.fdg",
            "std/*.fdg", "experiments/indent/corpus/*.fdg"]
    out = []
    for p in pats:
        out += sorted(glob.glob(os.path.join(ROOT, p), recursive=True))
    return sorted(set(out), key=out.index)


def group(rel):
    if rel.startswith("experiments/"):
        return "big program (minidb)"
    if rel.startswith("tests/"):
        return "tests"
    if rel.startswith("bench/"):
        return "bench"
    return "std"


def main():
    texts, meta = {}, []
    for f in files():
        rel = os.path.relpath(f, ROOT)
        src = open(f).read()
        meta.append(rel)
        for name, colon, ind in VARIANTS:
            t = src if colon is None else convert.to_indent(src, colon)
            texts[rel + "|" + name] = convert.reindent(t, ind)
    res = subprocess.run(["node", os.path.join(HERE, "tokens.cjs")], input=json.dumps(texts),
                         capture_output=True, text=True, check=True)
    counts = json.loads(res.stdout)
    data = {rel: {name: {"o200k": counts[rel + "|" + name][0], "cl100k": counts[rel + "|" + name][1],
                         "lines": texts[rel + "|" + name].count("\n") + 1}
                  for name, _, _ in VARIANTS} for rel in meta}
    json.dump(data, open(os.path.join(HERE, "tokens.json"), "w"), indent=1)
    names = [v[0] for v in VARIANTS]
    md = ["# Tokens per file (o200k_base)", "",
          "| file | lines braces | lines indent | " + " | ".join(names) + " | saving indent 4 |",
          "|---|---:|---:|" + "---:|" * len(names) + "---:|"]
    for rel in meta:
        d = data[rel]
        b, i = d["braces 4"]["o200k"], d["indent 4"]["o200k"]
        md.append(f"| {rel} | {d['braces 4']['lines']} | {d['indent 4']['lines']} | "
                  + " | ".join(str(d[n]["o200k"]) for n in names) + f" | {100 * (b - i) / b:.1f}% |")
    open(os.path.join(HERE, "tokens.md"), "w").write("\n".join(md) + "\n")
    # summary to stdout
    for enc in ("o200k", "cl100k"):
        print(f"== {enc}")
        for g in ["tests", "bench", "std", "big program (minidb)", "all"]:
            rs = [r for r in meta if g == "all" or group(r) == g]
            tot = {n: sum(data[r][n][enc] for r in rs) for n in names}
            print(g, len(rs), tot)
        sav = [100 * (data[r]["braces 4"][enc] - data[r]["indent 4"][enc]) / data[r]["braces 4"][enc]
               for r in meta]
        print("saving per file: median %.1f min %.1f max %.1f" % (statistics.median(sav), min(sav), max(sav)))


if __name__ == "__main__":
    main()
