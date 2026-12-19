#!/usr/bin/env python3
"""spec/stability.md is the one list of what is stable. Its tables say for each page `| `NAME` | stable | note |` or
`| `NAME` | experimental | note |`; a page is marked as experimental below its heading exactly when its row says so.
A part of a page has a row `| `part` (in `NAME`) | experimental | note |`, and its page says so when the page itself is
stable. Each experimental part has a row in the tables of what may change, and no other has. Run by tests/spec.sh.
Usage: python3 tests/stability.py"""
import os, re, sys

os.chdir(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MARK = "Experimental in 1.0: may change in a 1.x release (`fledge spec stability`)."
bad = []
state, parts, change = {}, {}, set()
table = None
for n, line in enumerate(open("spec/stability.md", encoding="utf-8"), 1):
    if not line.startswith("|"):
        table = None
        continue
    cells = [c.strip() for c in line.strip().strip("|").split("|")]
    if table is None:
        table = {"Status": "state", "May change in 1.x": "change"}.get(cells[1]) or bad.append(f"line {n}: unknown table")
        continue
    if set(cells[0]) == {"-"}:
        continue
    # "`freeze`, rings (in `concurrency`)": each with its page
    names, _, page = cells[0].partition(" (in `")
    page = page.rstrip("`)")
    names = [x.strip().strip("`") for x in names.split(", ")]
    if table == "change":
        change |= {(x, page) for x in names}
        continue
    if cells[1] not in ("stable", "experimental"):
        bad.append(f"line {n}: the status is `stable` or `experimental`, not `{cells[1]}`")
    for x in names:
        (parts if page else state)[(x, page)] = cells[1]

pages = {os.path.basename(f)[:-3]: f for d in ("spec", "spec/modules") for f in (f"{d}/{x}" for x in sorted(os.listdir(d))) if f.endswith(".md")}
for (name, _), s in state.items():
    if name not in pages:
        if name != "SPEC.md":
            bad.append(f"`{name}` has a row but no page")
        continue
    blocks = open(pages[name], encoding="utf-8").read().split("\n\n")
    marked = len(blocks) > 1 and blocks[0].startswith("# ") and "\n" not in blocks[0] and blocks[1] == MARK
    if marked != (s == "experimental") or not marked and MARK in blocks:
        bad.append(f"{pages[name]}: the row in spec/stability.md says {s}, so the page {'needs' if s == 'experimental' else 'must not have'} this paragraph alone below its heading: {MARK}")
for (name, page) in parts:
    text = open(pages[page], encoding="utf-8").read() if page in pages else ""
    if name.lower() not in text.lower() or state.get((page, "")) == "stable" and "Experimental in 1.0" not in text:
        bad.append(f"`{name}` (in `{page}`): the page does not say that it is experimental")
want = {k for k, s in {**state, **parts}.items() if s == "experimental"}
bad += [f"no row says what may change in `{a}`{f' (in `{b}`)' if b else ''}" for a, b in sorted(want - change)]
bad += [f"`{a}`{f' (in `{b}`)' if b else ''} is not experimental, or has no status, but a row says what may change" for a, b in sorted(change - want)]
for b in bad:
    print("FAIL stability:", b)
sys.exit(1 if bad else 0)
