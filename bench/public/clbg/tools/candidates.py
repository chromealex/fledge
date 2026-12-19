#!/usr/bin/env python3
"""Lists the published programs of each task, fastest first, with the make line from their page.
Reads only the official data (upstream/repo/public): data.csv and program/*.html."""
import csv, html, os, re, sys
UP = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "upstream", "repo", "public")
TASKS = ["nbody", "fannkuchredux", "spectralnorm", "binarytrees", "mandelbrot", "fasta", "knucleotide", "revcomp", "pidigits", "regexredux"]

def make_line(task, lang, pid):
    p = os.path.join(UP, "program", f"{task}-{lang}-{pid}.html")
    if not os.path.exists(p):
        return None
    t = re.sub(r"<[^>]+>", "", html.unescape(open(p, encoding="utf-8", errors="replace").read()))
    i = t.find("MAKE:")
    j = t.find("COMMAND LINE:")
    return t[i + 5:t.find("to complete", i)].strip() if i >= 0 else "", t[j + 13:t.find("PROGRAM OUTPUT", j)].strip()

def candidates(task, lang):
    rows = [r for r in csv.DictReader(open(os.path.join(UP, "data", "data.csv"))) if r["name"] == task and r["lang"] == lang and int(r["status"]) == 0]
    if not rows:
        return []
    n = max(int(r["n"]) for r in rows)
    rows = sorted([r for r in rows if int(r["n"]) == n], key=lambda r: float(r["elapsed-time(s)"]))
    return [(r["id"], float(r["elapsed-time(s)"]), make_line(task, lang, r["id"])) for r in rows]

if __name__ == "__main__":
    langs = sys.argv[2:] or ["gcc", "clang", "gpp", "rust"]
    for t in ([sys.argv[1]] if len(sys.argv) > 1 and sys.argv[1] != "all" else TASKS):
        for l in langs:
            for pid, s, mk in candidates(t, l)[:6]:
                print(f"{t} {l}#{pid} {s:.2f}s :: {mk[0].splitlines()[0] if mk and mk[0] else '?'} :: {mk[1] if mk else ''}")
