#!/usr/bin/env python3
"""Marks the best value of each table row with 🟢 (and bold) and the worst with 🔴; ties get the same mark.

Lower is better (time, memory, size, tokens), unless the line just above the table header is
<!-- higher is better --> (requests per second, throughput).
As a library: mark_row(cells) for generated tables (bench/run.py and the module benchmarks).
As a command: bench/marks.py FILE.md ...   re-marks every table in place, so it can run again after an edit.
"""
import re, sys

BEST, WORST = "🟢", "🔴"
TOL = 0.03  # results closer than this (or than the noise between runs) are the same
LEGEND = f"{BEST} best in row, {WORST} worst in row; values within 3% (or within run-to-run noise) of each other count as a tie."

def plain(cell):
    return cell.replace(BEST, "").replace(WORST, "").replace("**", "").strip()

def number(cell):
    try:
        return float(plain(cell).replace(",", ""))
    except ValueError:
        return None

def ties(v, target, tol, higher_better):
    """v is as good as target, within the tolerance"""
    return abs(v - target) <= tol * max(abs(target), abs(v))

def mark_row(cells, higher_better=False, tol=TOL):
    """cells: the value cells of one row, as text. Returns them marked; rows with fewer than 2 numbers, or whose
    values are all within tol of each other, stay plain. tol: relative, e.g. max(3%, spread of the runs)."""
    cells = [plain(c) for c in cells]
    nums = [number(c) for c in cells]
    have = [n for n in nums if n is not None]
    if len(have) < 2:
        return cells
    best, worst = (max(have), min(have)) if higher_better else (min(have), max(have))
    if ties(worst, best, tol, higher_better):
        return cells
    out = []
    for c, n in zip(cells, nums):
        good = n is not None and ties(n, best, tol, higher_better)
        bad = n is not None and ties(n, worst, tol, higher_better)
        out.append(f"{BEST} **{c}**" if good else f"{WORST} {c}" if bad else c)
    return out

def direction(chart, before_header):
    """The chart flag or the comment directly above a Markdown header sets the direction."""
    options = re.sub(r'"[^"]*"', '', chart)
    return "higher" in options.split() or before_header.strip() == "<!-- higher is better -->"

def mark_file(path):
    lines = open(path, encoding="utf-8").read().split("\n")
    higher, in_table, chart = False, False, ""
    for i, line in enumerate(lines):
        if line.startswith("<!-- chart:"):
            chart = line
        elif line.startswith("#"):
            chart = ""
        if re.match(r"^\|[-:| ]+\|$", line.strip()):           # separator under a header
            in_table = True
            higher = direction(chart, lines[i - 2] if i >= 2 else "")
            chart = ""
            continue
        if in_table and line.startswith("|"):
            parts = line.strip().strip("|").split("|")
            if plain(parts[0]).lower() in ("total",):           # sums: still compare, they are values too
                pass
            lines[i] = "| " + " | ".join([parts[0].strip(), *mark_row(parts[1:], higher)]) + " |"
        else:
            in_table = False
    open(path, "w", encoding="utf-8", newline="\n").write("\n".join(lines))

if __name__ == "__main__":
    for p in sys.argv[1:]:
        mark_file(p)
