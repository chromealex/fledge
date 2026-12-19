#!/usr/bin/env python3
"""Lists every benchmark row where Fledge is not marked 🟢 (bench/marks.py), sorted by its gap to the best.

Usage: bench/losses.py [FILE.md ...] > bench/LOSSES.md   (default: bench/README.md, bench/*/README.md, bench/shaders/*/README.md)
Compiled tables: the Fledge column is `fledge --release` (or `Fledge release`, or `Fledge`/`fledge` when it is the
only one). Tables with interpreters (a `fledge interp` column): the best of the Fledge columns. Gap = Fledge / best
(best / Fledge for tables marked `higher`). The load is read from the chart caption ("load N") or from the text
above the table.
"""
import glob, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
GREEN = "🟢"

def num(cell):
    m = re.search(r"-?\d+(?:\.\d+)?(?:e[+-]?\d+)?", cell.replace(",", ""))
    return float(m.group()) if m else None

def cells(line):
    return [c.strip() for c in line.strip().strip("|").split("|")]

def fledge_cols(cols):
    low = [c.lower().replace("**", "") for c in cols]
    if any("interp" in c for c in low):  # interpreters / scripting: best Fledge mode
        return [i for i, c in enumerate(low) if c.startswith("fledge") and "1 thread" not in c and "no-asm" not in c]
    for want in ("fledge --release", "fledge release"):
        if want in low:
            return [low.index(want)]
    return [i for i, c in enumerate(low) if c in ("fledge", "fledge, hand-written")][:1]

own = []  # rows won by another mode of Fledge than the one compared

def scan(path):
    L = open(path).read().split("\n")
    out, h2, h3, chart, load_text, i = [], "", "", None, None, 0
    while i < len(L):
        l = L[i]
        if l.startswith("## "):
            h2, h3, chart, load_text = l[3:].strip(), "", None, None
        elif l.startswith("### "):
            h3, chart = l[4:].strip(), None
        elif l.startswith("<!-- chart:"):
            chart = l
        m = re.search(r"load (?:about |~)?(\d+(?:\.\d+)?(?:[-–]\d+)?)", l)
        if m and not l.startswith("|"):
            load_text = m.group(1)
        if l.startswith("|") and i + 1 < len(L) and L[i + 1].startswith("|---"):
            cols = cells(l)[1:]
            higher = bool(chart and re.search(r"\shigher\b", chart))
            cap = re.search(r"load (?:about |~)?(\d+(?:\.\d+)?)", chart or "")
            load = cap.group(1) if cap else load_text or "?"
            title = re.search(r'title="([^"]*)"', chart or "")
            name = h3 or (title.group(1) if title else h2)
            if title and h3 and h2 and not h3.lower().startswith(h2.lower().split()[0] if h2 else "\0"):
                name = f"{h2}: {h3}"
            fc = [] if "xeon" in (chart or "") else fledge_cols(cols)  # the old Xeon table was not measured again
            j = i + 2
            while j < len(L) and L[j].startswith("|"):
                row = cells(L[j])
                rname, vals = row[0].replace("**", ""), row[1:]
                marked = any(GREEN in v or "🔴" in v for v in vals)
                if fc and marked and not any(GREEN in vals[k] for k in fc if k < len(vals)):
                    fv = [(num(vals[k]), cols[k]) for k in fc if k < len(vals) and num(vals[k]) is not None]
                    others = [(num(v), cols[k]) for k, v in enumerate(vals) if k not in fc and num(v) is not None]
                    if fv and others:
                        f = (max if higher else min)(fv)
                        b = (max if higher else min)(others)
                        bests = [c for v, c in others if v == b[0]]
                        if b[0] and f[0] and all(c.lower().startswith("fledge") for c in bests):
                            rest = [x for x in others if not x[1].lower().startswith("fledge")]
                            r = (max if higher else min)(rest) if rest else (None, "–")
                            first = r[0] is None or (f[0] >= r[0] if higher else f[0] <= r[0])
                            own.append((os.path.relpath(path, ROOT), name, rname, f[0], b[0], bests[0], r, first))
                            counts = False
                        else:
                            counts = True
                        if counts and b[0] and f[0]:
                            gap = b[0] / f[0] if higher else f[0] / b[0]
                            out.append((gap, os.path.relpath(path, ROOT), name, rname, f, b[0], bests, load, higher))
                j += 1
            i = j
            continue
        i += 1
    return out

files = sys.argv[1:] or [os.path.join(HERE, "README.md"), *sorted(glob.glob(os.path.join(HERE, "*", "README.md"))),
                         *sorted(glob.glob(os.path.join(HERE, "shaders", "*", "README.md")))]
files = list(dict.fromkeys(os.path.realpath(f) for f in files))
rows = sorted((r for f in files for r in scan(f)), key=lambda r: -r[0])

def kind(name, rname):
    t = (name + " " + rname).lower()
    for k, words in (("memory", ("memory", " mb")), ("size", ("size", " kb", "binary", "tokens", "lines")),
                     ("build", ("build", "compile", "check")), ("throughput", ("per second", "throughput", "mb/s", "ops/s", "requests"))):
        if any(w in t for w in words):
            return k
    return "time"
print("# Losses: rows where Fledge is not the best\n")
print("Made by `python3 bench/losses.py > bench/LOSSES.md` from the tables of bench/README.md, bench/modules/README.md and")
print("bench/*/README.md. Fledge = `fledge --release` in compiled tables, the best Fledge mode (run, interp) in")
print("interpreter and scripting tables. Gap = Fledge / best (best / Fledge where higher is better). Rows within the")
print("tie tolerance of marks.py are 🟢 and not listed. Load = load average while the table was measured.\n")
print("Baseline for 1.0: every table measured again on 18 December 2026 after all feature branches were merged")
print("(integration commit 3a139f9), Apple M3 Ultra, macOS 15.6, with other software and agents running; best of 5")
print("where the runner has --min, else median of 5 (scripting, generics, f32, shaders, jobs, llm, mail, websocket).")
print("Not measured again: the old 2-core Xeon table (left out here), source tokens of the module tables.\n")
print(f"{len(rows)} rows in all. Three lists: speed (run time, throughput, latency, build time), memory, size.\n")
groups = [("Speed: run time, throughput, latency, build time", ("time", "throughput", "build")), ("Peak memory", ("memory",)),
          ("Size of the program or source", ("size",))]
for title, kinds in groups:
    part = [r for r in rows if kind(r[2], r[3]) in kinds]
    print(f"## {title} ({len(part)} rows)\n")
    print("| # | gap | table | row | Fledge | best | best is | load |\n|---:|---:|---|---|---:|---:|---|---:|")
    for n, (gap, f, name, rname, fv, bv, bests, load, higher) in enumerate(part, 1):
        fcol = f" ({fv[1]})" if "interp" in fv[1].lower() or "run" in fv[1].lower() else ""
        print(f"| {n} | {gap:.2f}x | {f}: {name} | {rname} | {fv[0]:g}{fcol} | {bv:g} | {', '.join(bests)} | {load} |")
    print()
print(f"## Won by another Fledge mode ({len(own)} rows)\n")
print("The best value is Fledge's, but of another mode than the one compared above: the fast build, one thread, or code")
print("written out by hand. The last column says whether the compared mode alone would be first too.\n")
print("| table | row | compared | best | best is | best of the others | compared mode first |\n|---|---|---:|---:|---|---|---|")
for f, name, rname, fv, bv, c, (rv, rc), first in own:
    print(f"| {f}: {name} | {rname} | {fv:g} | {bv:g} | {c} | {'–' if rv is None else f'{rv:g} ({rc})'} | {'yes' if first else 'no'} |")
print()
print(open(os.path.join(HERE, "losses-notes.md")).read().rstrip())
