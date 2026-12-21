#!/usr/bin/env python3
"""Size rows only: builds the Fledge programs of the program size tables again and puts their sizes in
bench/programs.json (README tables, made by charts.py), the size tables of bench/modules/README.md and
bench/zero/results.json. Run times and the other languages' sizes stay. Usage: python3 bench/sizes.py"""
import json, os, re, subprocess, sys, tempfile, time
HERE = os.path.dirname(os.path.abspath(__file__))
FLEDGE = os.environ.get("FLEDGE", os.path.join(HERE, "..", "target", "release", "fledge"))
TMP = tempfile.mkdtemp()
BENCH = ["fib", "sieve", "matmul", "nbody", "collatz", "words", "trees", "sort", "text", "pipeline"]

def size(src, release):
    out = os.path.join(TMP, os.path.basename(src) + (".r" if release else ".f"))
    subprocess.run([FLEDGE, "build", *(["--release"] if release else []), src, "-o", out], check=True, capture_output=True)
    return os.path.getsize(out)

# README: bench/programs.json, as bench/run.py --save writes it (KB of 1,024 bytes)
path = os.path.join(HERE, "programs.json")
d = json.load(open(path))
sk = d["compiled"]["size_kb"]
for b in BENCH:
    src = os.path.join(HERE, b, b + ".fdg")
    for col, rel in (("Fledge release", True), ("Fledge fast", False)):
        sk[b][col] = float(f"{size(src, rel) / 1024:.4g}")
    print(b, sk[b]["Fledge release"], sk[b]["Fledge fast"], file=sys.stderr)
d["compiled"]["size_measured"] = f"{time.strftime('%d %B %Y').lstrip('0')}, bench/sizes.py"  # shown in the captions
import summary
open(path, "w").write(summary.dump(d) + "\n")

# bench/zero/results.json and its size table in bench/README.md: KB of 1,000 bytes there
zp = os.path.join(HERE, "zero", "results.json")
z = json.load(open(zp))
zs = {}
for b, row in z["programs"].items():
    src = os.path.join(HERE, b, b + ".fdg")
    for col, rel in (("Fledge release", True), ("Fledge fast", False)):
        row["size_kb"][col] = zs[b, col] = size(src, rel) / 1000
json.dump(z, open(zp, "w"), indent=1)
rp = os.path.join(HERE, "README.md")
lines, at, cols = open(rp).read().split("\n"), False, []
NAMES = {"fib(42)": "fib", "collatz, 5M": "collatz"}
for i, l in enumerate(lines):
    if l.startswith("<!-- chart:"):
        at = "chart: zero-size " in l
    elif at and l.startswith("| |"):
        cols = [c.strip() for c in l.strip("|").split("|")]
    elif at and l.startswith("| ") and not l.startswith("|---"):
        cells = [c.strip() for c in l.strip("|").split("|")]
        b = NAMES.get(cells[0])
        for j, c in enumerate(cols):
            if b and (b, c) in zs:
                cells[j] = f"{zs[b, c]:.3g}"
        lines[i] = "| " + " | ".join(re.sub(r"[🟢🔴*]", "", c).strip() for c in cells) + " |"
open(rp, "w").write("\n".join(lines))

# bench/modules/README.md: the Fledge cells of each table whose title names the size of the program
mp = os.path.join(HERE, "modules", "README.md")
lines = open(mp).read().split("\n")
module, title, cols, chart = None, "", [], None
AGAIN = f"; Fledge sizes: {time.strftime('%d %B %Y').lstrip('0')}, bench/sizes.py"
ONE = {"http": "server", "mail": "send", "llm": "client"}  # tables with one row "binary, KB"
for i, l in enumerate(lines):
    m = re.match(r"## (\w+)", l)
    if m:
        module = m.group(1).lower()
    m = re.match(r'<!-- chart: \S+ .*title="([^"]*)"', l)
    if m:
        title, chart = m.group(1), i
    if l.startswith("| |"):
        cols = [c.strip() for c in l.strip("|").split("|")]
        continue
    if not (l.startswith("| ") and "size" in title.lower() and "source" not in title.lower() and "KB" not in l[:3]):
        continue
    cells = [c.strip() for c in l.strip("|").split("|")]
    task = cells[0]
    name = ONE.get(module) if task.startswith("binary") else task
    src = os.path.join(HERE, "modules", module or "", f"{name}.fdg")
    if not name or not os.path.exists(src) or not any(c.startswith("fledge") for c in cols):
        continue
    for j, c in enumerate(cols):
        if c in ("fledge --release", "fledge"):
            kb = size(src, c == "fledge --release") / 1024
            old = re.sub(r"[^\d.]", "", cells[j])
            cells[j] = str(int(kb)) if task.startswith("binary") else (f"{kb:.0f}" if "." not in old else f"{kb:.3g}")
    lines[i] = "| " + " | ".join(re.sub(r"[🟢🔴*]", "", c).strip() for c in cells) + " |"
    if chart is not None and "Fledge sizes:" not in lines[chart]:
        lines[chart] = re.sub(r'caption="([^"]*)"', lambda m: f'caption="{m.group(1)}{AGAIN}"', lines[chart])
    print(module, task, cells[cols.index("fledge --release")] if "fledge --release" in cols else "", file=sys.stderr)
open(mp, "w").write("\n".join(lines))
