#!/usr/bin/env python3
"""Data that parts of parallel code could change at the same time (spec/concurrency.md, "The rule"), over the same ways
between threads as tests/threads_ptr.py: for each kind of data that can be changed, a program that changes it there and
one that only reads it. Then the arrays in which one struct stands twice (FDG1034), run with 1 and 8 threads.
Usage: python3 tests/threads_share.py FLEDGE"""
import json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

from threads_ptr import GLOBAL, INSIDE, ONLY, WAYS

HEAD = """use http
use jobs
use websocket

struct Cell {
	n: int
}

struct List {
	l: [int]
}

struct Deep {
	c: Cell
	l: List
}

struct Box[A] {
	v: A
}

struct Chain {
	next: Chain?
	n: int
}

enum Shape {
	Empty
	Full(Cell)
}

interface Add {
	fn add(x: Self)
}

impl Add for Cell {
	fn add(x: Cell) { x.n += 1 }
}

impl Add for List {
	fn add(x: List) { push(x.l, 1) }
}

struct Holder {
	a: Add
}

fn maybe(c: Cell) -> Cell? { return c }

fn tried(c: Cell) -> Cell! { return c }

"""
# type: an expression that makes one, and the change of h
DATA = {
    "Cell": ("Cell { n: 1 }", "h.n += 1"), "List": ("List { l: [1] }", "push(h.l, 1)"), "Deep": ("Deep { c: Cell { n: 1 }, l: List { l: [1] } }", "h.l.l[0] = 2"),
    "[int]": ("[1, 2]", "h[0] = 2"), "[[int]]": ("[[1], [2]]", "push(h[1], 2)"), "[Cell]": ("[Cell { n: 1 }]", "h[0].n += 1"), "{int: int}": ("{1: 1}", "h[1] = 2"),
    "{str: [Cell]}": ('{"a": [Cell { n: 1 }]}', 'h["a"][0].n += 1'), "Box[Cell]": ("Box { v: Cell { n: 1 } }", "h.v.n += 1"), "Chain": ("Chain { next: none, n: 1 }", "h.n += 1"),
    "Cell?": ("maybe(Cell { n: 1 })", "if let c = h { c.n += 1 }"), "Cell!": ("tried(Cell { n: 1 })", "if let c = h { c.n += 1 }"), "Add": ("List { l: [1] }", "add(h)"), "Holder": ("Holder { a: Cell { n: 1 } }", "add(h.a)"),
    "Shape": ("Shape.Full(Cell { n: 1 })", "match h {\n\t\tFull(c) => { c.n += 1 }\n\t\tEmpty => {}\n\t}"),
}
FLAT = {"Cell", "Chain"}  # the change is one of the item itself, which a part of `parallel for` may make
# the ways on which the same data would be changed by two threads; on the others a thread gets a copy, or what it made
SHARED = {"parallel for", "parallel for, another name", "parallel for, items", "parallel lines", "function value", "function value, two names", "function value, given",
          "function value in another", "function value, returned", "function value in a struct, array, map", "http handler", "websocket handler", "timer", "timer, again and again", *GLOBAL}
COPIED = {"spawn", "channel", "mutex", "result of a task", "cancellation", "result of a line", "function value from a line", "function value in a struct, from a line", "function value from a slot",
          "function value from a function, in a slot", "generic function", "channel in a generic function", "slot", "job", "freeze"}
PLAIN = {"ring"}  # takes copies of plain data only
FLAT_ONLY = {"Cell", "Box[Cell]"}
# arrays with one struct twice, and how to make them
TWICE = {
    "literal": "let c = Cell { n: 0 }\n\tlet es = [c, Cell { n: 0 }, c]", "array of one name": "let c = Cell { n: 0 }\n\tlet es = map(array(300, 0), i => c)",
    "map": "let c = Cell { n: 0 }\n\tlet es = map(range(0, 300), i => c)", "push": "let es = cells()\n\tpush(es, es[3])", "insert": "let es = cells()\n\tinsert(es, 0, es[3])",
    "item": "let es = cells()\n\tes[200] = es[0]", "function": "let es = cells()\n\tput(es, es[7])", "filter": "let c = cells()\n\tlet es = filter([c[1], c[2], c[1]], x => x.n >= 0)",
    "slice": "let c = cells()\n\tc[2] = c[1]\n\tlet es = slice(c, 1, 5)", "sort": "let es = cells()\n\tes[9] = es[1]\n\tsort_by(es, x => x.n)", "two arrays": "let c = cells()\n\tlet es = [c[1]]\n\tfor x in c { push(es, x) }",
    "map of arrays": "let c = cells()\n\tlet m = {1: [c[1]], 2: [c[1]]}\n\tlet es: [Cell] = []\n\tfor k in keys(m) {\n\t\tfor x in m[k] { push(es, x) }\n\t}", "copy keeps it": "let c = Cell { n: 0 }\n\tlet es = copy([c, c])",
}
ONCE = {"array": "let es = array(300, Cell { n: 0 })", "made": "let es = cells()", "copies": "let c = Cell { n: 0 }\n\tlet es = map(range(0, 300), i => Cell { n: c.n })", "reversed": "let es = cells()\n\treverse(es)", "empty": "let es: [Cell] = []", "one": "let es = [Cell { n: 0 }]"}


def program(t, v, way, change):
    main, more = way
    see = "fn see(h: TT) -> int {\n" + (f"\t{change}\n" if change else "") + "\treturn 1\n}\n\n"
    return HEAD + re.sub("TT|VV", lambda m: t if m[0] == "TT" else v, more + see + "fn main() {\n\t" + main + "\n}\n")


def main():
    fledge, bad = os.path.abspath(sys.argv[1]), []
    ways = WAYS | GLOBAL | ONLY
    bad += [f"FAIL the way `{w}` of tests/threads_ptr.py is not in SHARED, COPIED or PLAIN" for w in set(ways) - SHARED - COPIED - PLAIN]
    cases = []
    for t, (v, change) in DATA.items():
        for n, w in ways.items():
            no = n in SHARED and not (n == "parallel for, items" and t in FLAT)
            taken = n in PLAIN and t not in FLAT_ONLY
            # what only reads is fine everywhere, but a global, which parallel code copies into a local and no task may use as a `var`
            cases += [(t, n, w, v, change, no or taken), (t, n, w, v, "", taken or n in GLOBAL)]
        cases += [(t, n, w, v, change, False) for n, w in INSIDE.items()]
    with tempfile.TemporaryDirectory() as d:
        def run(k, text, *args, **more):
            f = f"{d}/p{k}.fdg"
            with open(f, "w") as out:
                out.write(text)
            return subprocess.run([fledge, *args, f], capture_output=True, text=True, **more)

        def one(a):
            k, (t, n, w, v, change, refused) = a
            r = run(k, program(t, v, w, change), "check")
            try:
                errors = json.loads(r.stdout).get("errors", [])
            except ValueError:
                errors = [{"code": "no answer", "message": r.stderr[:200]}]
            if not any(e["code"] in ("FDG0011", "FDG0012") for e in errors) if refused else errors:
                bad.append(f"FAIL {t}, {n}, {'changed' if change else 'read'}: {'FDG0011 or FDG0012 expected' if refused else 'must compile'}, got " + ("; ".join(f"{e['code']} {e['message']}" for e in errors) or "no error"))

        def twice(a):
            k, (n, make, code, threads, mode) = a
            cells = "struct Cell {\n\tn: int\n}\n\nfn cells() -> [Cell] { return map(range(0, 300), i => Cell { n: 0 }) }\n\nfn put(es: [Cell], c: Cell) { push(es, c) }\n\n"
            for loop in ("parallel for e in es { e.n += 1 }", "parallel for i in 0..len(es) { es[i].n += 1 }"):
                r = run(f"r{k}", f"{cells}fn main() {{\n\t{make}\n\t{loop}\n\tprint(all(es, e => e.n == 1))\n}}\n", "run", *mode, env=os.environ | {"FLEDGE_THREADS": threads})
                if (code not in r.stdout + r.stderr) if code else r.stdout.strip() != "true":
                    bad.append(f"FAIL items of {n}, {threads} threads {' '.join(mode)}: {code or 'true'} expected, got {(r.stdout + r.stderr)[:300]}")

        runs = [(n, m, c, t, mode) for group, c in ((TWICE, "FDG1034"), (ONCE, "")) for n, m in group.items() for t in "18" for mode in ([], ["--interpret"])]
        with ThreadPoolExecutor(6) as ex:
            list(ex.map(one, enumerate(cases)))
            list(ex.map(twice, enumerate(runs)))
    print("\n".join(sorted(bad)) or f"threads_share: ok, {len(cases) + 2 * len(runs)} programs")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
