#!/usr/bin/env python3
"""Looks for data races that `fledge check` accepts. SPEC.md promises that there are none.

    racefuzz.py [--hours 1] [--seed N] [--out DIR] [--fledge PATH] [--all]

Each program gives one array another name in some way (through an array, a struct, a call, a closure, a match ...),
outside the parallel code, inside it or in a function that it calls, and changes the array through that name on
several threads: in both kinds of `parallel`, in spawned calls, or in two jobs of a graph, which the runtime has to run
one after the other as they change the same data. The release C of every accepted program runs under ThreadSanitizer: a report is a finding. That the
checker rejects a program for sharing data is none; a program refused for another reason tests nothing and is one. --all tries each single way once (a few minutes), then stops; otherwise ways are
chained at random. Findings: OUT/findings/<ways>.fdg with the report; statistics: OUT/stats.jsonl.
"""
import argparse
import itertools
import json
import os
import random
import re
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import clock  # noqa: E402
from run import ENV  # noqa: E402

HEAD = """struct B {
	v: [int]
}
struct Cell {
	n: int
}
enum M { Has([int]), No }
fn same(a: [int]) -> [int] {
	return a
}
fn first[T](a: [T]) -> T {
	return a[0]
}
fn passed(a: [int], n: int) -> [int] {
	if n == 0 {
		return a
	}
	return passed(a, n-1)
}
fn give(a: [int]) -> fn() -> [int] {
	return () => a
}
fn bump(a: [int]) {
	a[0] += 1
}
"""
# {x}: the name there is, {y}: the new one. The part after `|` closes what the first opens.
WAYS = {
    "let": "let {y} = {x}",
    "item": "let {y}w = [{x}]\nlet {y} = {y}w[0]",
    "ret": "let {y} = same({x})",
    "generic": "let {y} = first([{x}])",
    "recursion": "let {y} = passed({x}, 3)",
    "struct": "let {y}b = B {{ v: {x} }}\nlet {y} = {y}b.v",
    "push": "let {y}w: [[int]] = []\npush({y}w, {x})\nlet {y} = {y}w[0]",
    "store": "let {y}w = [[0]]\n{y}w[0] = {x}\nlet {y} = {y}w[0]",
    "field": "let {y}b = B {{ v: [0] }}\n{y}b.v = {x}\nlet {y} = {y}b.v",
    "map": "let {y}m = {{\"a\": {x}}}\nlet {y} = {y}m[\"a\"]",
    "get": "let {y}m = {{\"a\": {x}}}\nlet {y} = get({y}m, \"a\", [0])",
    "mapped": "let {y} = map([0], z => {x})[0]",
    "filter": "let {y} = filter([{x}], z => len(z) > 0)[0]",
    "slice": "let {y} = [{x}, {x}][1..][0]",
    "shallow": "let {y} = copy([{x}])[0]",
    "repeated": "let {y} = map(array(2, 0), z => {x})[1]",
    "closure": "let {y}f = give({x})\nlet {y} = {y}f()",
    "option": "let {y}o: [int]? = {x}\nif let {y} = {y}o {{|}}",
    "default": "let {y}o: [int]? = {x}\nlet {y} = {y}o ?? [0]",
    "enum": "match Has({x}) {{\n\tNo => {{}}\n\tHas({y}) => {{|\t}}\n}}",
    "for": "for {y} in [{x}] {{|}}",
}
WRITES = {"item": "{x}[0] += 1", "call": "bump({x})", "push": "push({x}, 1)", "sort": "sort({x})", "pop": "if len({x}) > 1 {{\n\tlet p = pop({x})\n}}",
          "lambda": "let f: fn() = () => bump({x})\nf()", "read": "if {x}[0] < 0 {{\n\tprint(1)\n}}"}
PLACES = ["outside", "inside", "callee"]
THREADS = ["for", "lines", "spawn", "graph"]


def build(ways, write, place, threads):
    """The program; the ways are chained, the last name is written."""
    def wrap(x, inner, k=0):
        """Lines that name x anew with each way, around inner(last name)."""
        if k == len(ways):
            return inner(x)
        y = f"y{k}"
        a, _, b = WAYS[ways[k]].format(x=x, y=y).partition("|")
        body = wrap(y, inner, k + 1)
        if not b:
            return a.split("\n") + body
        return a.split("\n") + ["\t\t" + l for l in body] + b.split("\n")

    def put(x):
        return WRITES[write].format(x=x).split("\n")

    def on_threads(x, body):
        """body(x) on several threads."""
        if threads == "for":
            return ["parallel for i in 0..400 {"] + ["\t" + l for l in body(x)] + ["}"]
        fns.append(["fn work(x: [int]) -> int {"] + ["\tfor i in 0..200 {"] + ["\t\t" + l for l in body("x")] + ["\t}", "\treturn 0", "}"])
        if threads == "lines":
            return ["parallel {", f"\tlet r1 = work({x})", f"\tlet r2 = work({x})", "}"]
        if threads == "graph":  # the compiler has to see that both jobs change the same data, also under two names
            return ["let g = graph()", f"job(g, () => work({x}))", "job(g, () => work(xs))", "for n in 0..3 {", "\trun(g)", "}"]
        return [f"let t1 = spawn work({x})", f"let t2 = spawn work({x})", "print(wait(t1)+wait(t2))"]

    fns = []
    if place == "outside":
        main = wrap("xs", lambda y: on_threads(y, put))
    elif place == "inside":
        main = on_threads("xs", lambda x: wrap(x, put))
    else:
        fns.append(["fn callee(a: [int]) {"] + ["\t" + l for l in wrap("a", put)] + ["}"])
        main = on_threads("xs", lambda x: [f"callee({x})"])
    lines = [l for f in fns for l in f] + ["fn main() {", "\tlet xs = [3, 1, 2]"] + ["\t" + l for l in main] + ["\tprint(len(xs))", "}"]
    return HEAD + "\n".join(lines) + "\n"


def judge(fledge, src, work):
    """'rejected', 'clean', 'race' or 'broken', and the text that goes with it."""
    p, c, b = (os.path.join(work, n) for n in ("p.fdg", "p.c", "p"))
    with open(p, "w") as fh:
        fh.write(src)
    rc, out, err = clock.run([fledge, "check", p], timeout=20, env=ENV)
    if rc != 0:
        out = (out + err).decode("utf-8", "replace")
        # refused for another reason than shared data: such a program tests nothing
        return "rejected" if re.search(r'"code":"FDG001[12]"', out) and '"code":"FDG000' not in out else "broken", out
    rc, out, err = clock.run([fledge, "build", "--release", "--emit-c", c, p, "-o", b], timeout=120, env=ENV)
    if rc != 0:
        return "broken", (out + err).decode("utf-8", "replace")
    rc, out, err = clock.run(["clang", "-O1", "-g", "-fwrapv", "-w", "-fsanitize=thread", c, "-o", b, "-lm", "-pthread"], timeout=120)
    if rc != 0:
        return "broken", err.decode("utf-8", "replace")
    rc, out, err = clock.run([b], timeout=60, env=dict(ENV, TSAN_OPTIONS="halt_on_error=1:abort_on_error=0"))
    err = err.decode("utf-8", "replace")
    return ("race" if "ThreadSanitizer: data race" in err else "clean"), err


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hours", type=float, default=1.0)
    ap.add_argument("--active", action="store_true", help="--hours is active time (see clock.py), not wall-clock time")
    ap.add_argument("--seed", type=int, default=int(time.time()))
    ap.add_argument("--out", default=os.path.join(ROOT, "target", "racefuzz"))
    ap.add_argument("--fledge", default=os.path.join(ROOT, "target", "release", "fledge"))
    ap.add_argument("--all", action="store_true")
    a = ap.parse_args()
    os.nice(10)
    clock.start()
    found = os.path.join(a.out, "findings")
    os.makedirs(found, exist_ok=True)
    work = tempfile.mkdtemp(prefix="race-")
    r = random.Random(a.seed)
    st = {"worker": "race", "inputs": 0, "findings": 0, "rejected": 0, "clean": 0, "race": 0, "broken": 0, "start": time.time()}

    def programs():
        if a.all:
            for w, *rest in itertools.product(WAYS, WRITES, PLACES, THREADS):
                yield ([w], *rest)
            return
        while clock.goes_on(a.hours, not a.active, st["start"]):
            yield ([r.choice(list(WAYS)) for _ in range(r.randint(1, 3))], r.choice(list(WRITES)), r.choice(PLACES), r.choice(THREADS))

    reasons = {}
    for ways, write, place, threads in programs():
        src = build(ways, write, place, threads)
        kind, text = judge(os.path.abspath(a.fledge), src, work)
        st["inputs"] += 1
        st[kind] += 1
        if kind == "rejected":
            try:
                e = json.loads(text)["errors"][0]
                key = e["code"] + " " + e["message"][:60]
            except (ValueError, KeyError, IndexError):
                key = text[:80]
            reasons[key] = reasons.get(key, 0) + 1
        if kind in ("race", "broken") or write == "read" and kind == "race":
            name = os.path.join(found, f"{kind}-{'-'.join(ways)}.{write}.{place}.{threads}")
            if not os.path.exists(name + ".fdg"):
                st["findings"] += 1
                with open(name + ".fdg", "w") as fh:
                    fh.write(src)
                with open(name + ".txt", "w") as fh:
                    fh.write(text[:6000])
        with open(os.path.join(a.out, "stats.jsonl"), "a") as fh:
            fh.write(json.dumps(dict(st, now=time.time(), seconds=clock.active())) + "\n")
    print(json.dumps({k: st[k] for k in ("inputs", "rejected", "clean", "race", "broken")}))
    for k, n in sorted(reasons.items(), key=lambda x: -x[1]):
        print(f"{n:5} {k}")


if __name__ == "__main__":
    main()
