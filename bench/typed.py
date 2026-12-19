#!/usr/bin/env python3
"""The measured numbers that stand in sentences written by hand (README.md, bench/**/README.md), which no script updates.

Usage: bench/typed.py [--since COMMIT]
Prints file:line and the numbers of each such sentence, in two lists: the ones a table of the same page (or a data file
beside it) has, and the ones to check by hand. With --since it compares with the pages of that commit first: a number that
a table there had and the page's tables do not have any more is out of date; they are printed first and the exit code is 1.
With --versions also every line that names another version of a tool than the one found here; they count as out of date.
Blocks between <!-- NAME --> and <!-- /NAME --> are written by scripts and left out, and so are tables, code and charts.
"""
import glob, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOL = {"node": r"Node(?:\.js)?", "python": "C?Python", "ruby": "Ruby", "bun": "Bun", "php": "PHP", "lua": "Lua", "luajit": "LuaJIT", "rustc": "rustc"}
UNIT = r"(?:x\b|×|times\b|ms\b|s\b|seconds\b|µs\b|ns\b|MB\b|GB\b|KB\b|%|tokens\b)"
VALUE = re.compile(rf"(?<![\w.`/-])(\d[\d,]*(?:\.\d+)?)(?:(?:[-–]| to | and |, )(\d[\d,]*(?:\.\d+)?))?\s?({UNIT})")
CELL = re.compile(r"\d[\d,]*(?:\.\d+)?")


def split(text):
    """[(line number, line)] of the prose by hand, and the numbers of everything else on the page"""
    prose, rest, code, block = [], [], False, None
    for i, l in enumerate(text.split("\n"), 1):
        if l.startswith("```"):
            code = not code
        m = re.match(r"<!-- (/?)([a-z]+) -->", l)
        if m and (m[1] or f"<!-- /{m[2]} -->" in text):
            block = None if m[1] else m[2]
        elif l.startswith("|") or block:
            rest.append(l)
        elif not code and not l.startswith(("<!--", "![", "```", "    ")):
            prose.append((i, l))
    return prose, [x.replace(",", "") for l in rest for x in CELL.findall(l)]


def has(number, cells):
    """whether one of the cells, rounded like the number, is the number; one digit alone is found everywhere and says nothing"""
    if len(number.replace(",", "").replace(".", "").strip("0")) < 2:
        return False
    n = number.replace(",", "")
    d = len(n.split(".")[1]) if "." in n else 0
    return any(abs(float(c) - float(n)) <= 0.5001 * 10 ** -d and len(c.replace(".", "").lstrip("0")) >= len(n.replace(".", "").lstrip("0")) for c in cells)


def page(text):
    prose, cells = split(text)
    out = []
    for i, l in prose:
        for m in VALUE.finditer(l):
            for n in m[1], m[2]:
                if n and (n, m[3]) != ("3", "%"):  # the rule for equal values (marks.py), not a measurement
                    out.append((i, n, m[3], has(n, cells)))
    return out


def main():
    since = sys.argv[sys.argv.index("--since") + 1] if "--since" in sys.argv else None
    pages = ["README.md", *sorted(os.path.relpath(p, ROOT) for p in glob.glob(os.path.join(ROOT, "bench", "**", "README.md"), recursive=True) if "/upstream/" not in p)]
    stale, backed, hand = [], [], []
    for p in pages:
        new = page(open(os.path.join(ROOT, p), encoding="utf-8").read())
        old = set()
        if since:
            r = subprocess.run(["git", "show", f"{since}:{p}"], cwd=ROOT, capture_output=True, text=True)
            old = {(n, u) for _, n, u, ok in page(r.stdout) if ok} if r.returncode == 0 else set()
        lines = {}
        for i, n, u, ok in new:
            k = stale if not ok and (n, u) in old else backed if ok else hand
            lines.setdefault((id(k), i), []).append(f"{n} {u}")
            if len(lines[id(k), i]) == 1:
                k.append((f"{p}:{i}", lines[id(k), i]))
    if "--versions" in sys.argv:
        import reproduce
        found = {k: reproduce.version(c, p) for tools in (reproduce.COMPILERS, reproduce.INTERPRETERS) for k, (c, p, _) in tools.items()}
        for p in [*pages, "bench/REPRODUCE.md"]:
            for i, l in split(open(os.path.join(ROOT, p), encoding="utf-8").read())[0]:
                if "commit" in l or "numpy" in l or "Pillow" in l:
                    continue  # an old number with its origin; the Python that has these packages
                bad = [f"{m[0]} (now {found[k]})" for k, name in TOOL.items() if found.get(k) for m in re.finditer(rf"\b{name} (\d+(?:\.\d+)*)", l) if 2 < float(".".join(m[1].split(".")[:2])) < 50 and not reproduce.same(found[k], m[1])]
                if bad:
                    stale.append((f"{p}:{i}", bad))
    for title, rows in ("out of date: a table had it and has it no more, or another version was used", stale), ("in a table of the page", backed), ("to check by hand", hand):
        if rows:
            print(f"{title} ({len(rows)} lines)")
            for where, ns in rows:
                print(f"  {where}: {', '.join(ns)}")
    sys.exit(1 if stale else 0)


if __name__ == "__main__":
    main()
