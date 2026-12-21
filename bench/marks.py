#!/usr/bin/env python3
"""Marks the best value of each table row with 🟢 (and bold) and the worst with 🔴; ties get the same mark.

Lower is better (time, memory, size, tokens), unless the line just above the table header is
<!-- higher is better --> (requests per second, throughput).
As a library: mark_row(cells) for generated tables (bench/run.py and the module benchmarks).
As a command: bench/marks.py FILE.md ...   re-marks every table in place, so it can run again after an edit.
"""
import math, re, sys

BEST, WORST = "🟢", "🔴"
TOL = 0.03  # results closer than this (or than the noise between runs) are the same
LEGEND = f"{BEST} best in row, {WORST} worst in row; values within 3% (or within run-to-run noise) of each other count as a tie."
# Program sizes are compared in pages of 16 KB, as macOS on ARM64 lays out a program on disk (owner's choice of
# 21 December 2026): a program of 34.8 KB and one of 32.7 KB both take three pages. The tables keep the exact size.
PAGE = 16384
PAGES = "Program sizes count as a tie when they take as many pages of 16 KB (macOS on ARM64)."

def size_table(title, task=""):
    """1024 or 1000 (bytes in a KB of the table) if a table with this title, or a row with this name, gives the size
    of a built program; else None (sizes of source code and of SPIR-V are not counted in pages)"""
    t, r = title.lower(), task.lower()
    if r.startswith("binary, kb"):
        return 1024
    if "size" not in t or any(w in t for w in ("source", "spir", "shader", "token")):
        return None
    return 1000 if "zero" in t else 1024

def pages(kb, per_kb=1024):
    return math.ceil(kb * per_kb / PAGE)

# C#, Java and Kotlin are measured with the runtime they need (owner's choice of 21 December 2026; bench/langs.py
# with_runtime). In a table of program sizes they and C# AOT are compared with "Fledge static", the usual release
# build, which has its runtime inside, and the rest (built against the libraries of the system) with each other.
BYTECODE = ("C#", "C# AOT", "Java", "Kotlin")
OWN_CODE = ("Fledge static", "fledge static")

def bytecode_split(cols):
    """indices of the group with a runtime in a size table with a column of static Fledge; None without one"""
    if not cols or not any(c in OWN_CODE for c in cols) or not any(c in BYTECODE for c in cols):
        return None
    return [k for k, c in enumerate(cols) if c in BYTECODE or c in OWN_CODE]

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

def mark_row(cells, higher_better=False, tol=TOL, per_kb=None, cols=None):
    """cells: the value cells of one row, as text. Returns them marked; rows with fewer than 2 numbers, or whose
    values are all within tol of each other, stay plain. tol: relative, e.g. max(3%, spread of the runs).
    per_kb: sizes of programs in KB of this many bytes, compared in pages (size_table). cols: the names of the
    columns, for the bytecode group of a size table (bytecode_split)."""
    byte = bytecode_split(cols) if per_kb else None
    if byte:
        rest = [k for k in range(len(cells)) if k not in byte]
        out = list(cells)
        for k, c in zip(rest, mark_row([cells[k] for k in rest], higher_better, tol, per_kb)):
            out[k] = c
        for k, c in zip(byte, mark_row([cells[k] for k in byte], higher_better, tol, per_kb)):
            out[k] = c
        return out
    cells = [plain(c) for c in cells]
    nums = [number(c) for c in cells]
    if per_kb:
        nums, tol = [None if n is None else pages(n, per_kb) for n in nums], 0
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
    higher, in_table, chart, per_kb, header = False, False, "", None, []
    for i, line in enumerate(lines):
        if line.startswith("<!-- chart:"):
            chart = line
        elif line.startswith("#"):
            chart = ""
        if re.match(r"^\|[-:| ]+\|$", line.strip()):           # separator under a header
            in_table = True
            higher = direction(chart, lines[i - 2] if i >= 2 else "")
            header = [plain(c) for c in lines[i - 1].strip().strip("|").split("|")][1:]
            m = re.search(r'title="([^"]*)"', chart)
            per_kb = size_table(m[1]) if m and 'unit=" KB"' in chart else None
            chart = ""
            continue
        if in_table and line.startswith("|"):
            parts = line.strip().strip("|").split("|")
            if plain(parts[0]).lower() in ("total",):           # sums: still compare, they are values too
                pass
            lines[i] = "| " + " | ".join([parts[0].strip(), *mark_row(parts[1:], higher, per_kb=per_kb or size_table("", plain(parts[0])), cols=header)]) + " |"
        else:
            in_table = False
    open(path, "w", encoding="utf-8", newline="\n").write("\n".join(lines))

if __name__ == "__main__":
    for p in sys.argv[1:]:
        mark_file(p)
