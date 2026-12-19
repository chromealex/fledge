#!/usr/bin/env python3
"""Edits programs while they run (`fledge run --hot`): a loop frees the memory of its rounds by what the functions that
it calls do with their arguments, and an edit may change that.

    hotfuzz.py [--hours 1] [--active] [--seed N] [--out DIR] [--fledge PATH] [--count N]

Each program writes a new version of itself in its third round: another body for a function that gets data from before
the loop and from this round. It goes on until the new version runs, then for some rounds more, and looks at all that
it kept in each. Right is that all is there (exit 0), or that the edit starts the program again (exit 75). Findings:
OUT/findings/*.fdg with the output; statistics: OUT/stats.jsonl.
"""
import argparse
import json
import os
import random
import tempfile
import time

import clock
from run import ENV, ROOT

HEAD = """use fs
use time

struct Node {
	n: int
	name: str
	log: [str]
	at: {str: str}
}

fn text(i: int) -> str {
	return "node number "+str(i)+" with a long name"
}

fn node(i: int) -> Node {
	return Node { n: i, name: text(i), log: [text(i)], at: { "k": text(i) } }
}

fn put(all: [Node], x: Node) {
	push(all, x)
}

fn good(x: Node) -> bool {
	for l in x.log { if !starts_with(l, "node number ") || !ends_with(l, " with a long name") { return false } }
	return x.name == text(x.n) && x.at["k"] == text(x.n)
}
"""
# old: from before the loop; all: grows in it; more: made in the round
BODIES = ["let x = node(i)\n\tx.name = text(i)", "push(more, node(i))", "more[0].name = text(more[0].n)", "more[0].log = [text(i)]", "push(all, node(i))", "put(all, node(i))",
          "let x = node(i)\n\tpush(all, x)", "push(all, more[0])", "put(all, more[0])", "insert(all, 0, more[0])", "all[0] = node(i)", "all[0] = more[0]", "old.name = text(old.n)",
          "old.log = more[0].log", "push(old.log, text(i))", "push(old.log, more[0].log[0])", "old.at = { \"k\": text(old.n) }", "old.at[\"k\"] = text(old.n)", "old.at[more[0].name] = text(i)",
          "let x = old\n\tx.name = text(x.n)", "let f: fn(Node) = x => push(x.log, text(i))\n\tf(old)", "for x in [old, more[0]] { push(x.log, text(i)) }",
          "let x = match i%2 { 0 => old, _ => more[0] }\n\tpush(x.log, text(i))", "let t = old.log\n\tfor k in 0..40 { push(t, text(k)) }", "for k in 0..40 { more[0].at[str(k)] = text(k) }"]


# bodies that store nothing
READS = ["if len(all)+len(more)+old.n < 0 { print(i) }", "let n = len(join(map(all, x => x.name), old.name))\n\tif n < 0 { print(n) }", "for x in all { if x.n < 0 { print(i) } }",
         "let x = node(i)\n\tif x.name == old.name { print(i) }", "let t = old.log[0]+more[0].name\n\tif len(t) == 0 { print(t) }"]
# bodies that store into the same data, but make what they store in other ways
LIT = 'Node { n: i, name: text(i), log: [text(i)], at: { "k": text(i) } }'
SAME = [
    ["push(all, node(i))", f"push(all, {LIT})", "let x = node(i)\n\tpush(all, x)", f"let x = {LIT}\n\tpush(all, x)", "put(all, node(i))", "insert(all, len(all), node(i))", "let x = [node(i), node(i+1)]\n\tpush(all, x[i%2])",
     "let x = node(i)\n\tx.name = text(i)\n\tpush(all, x)", "let f: fn() -> Node = () => node(i)\n\tpush(all, f())", "all[0] = node(i)", f"all[0] = {LIT}", "let x = node(i)\n\tall[0] = x"],
    ["old.name = text(old.n)", "let t = text(old.n)\n\told.name = t", 'old.name = "node number "+str(old.n)+" with a long name"', "let x = node(old.n)\n\told.name = x.name", "let a = [text(old.n)]\n\told.name = a[0]"],
    ["push(old.log, text(i))", "let t = text(i)\n\tpush(old.log, t)", "old.log = [text(i)]", "let a = [text(i)]\n\told.log = a", "let x = node(i)\n\told.log = x.log", "let x = node(i)\n\tpush(old.log, x.log[0])",
     "insert(old.log, 0, text(i))", "for k in 0..40 { push(old.log, text(k)) }", "old.log = map(range(0, 5), k => text(k))"],
    ['old.at["k"] = text(old.n)', 'let t = text(old.n)\n\told.at["k"] = t', 'old.at = { "k": text(old.n) }', 'let m = { "k": text(old.n) }\n\told.at = m', "let x = node(old.n)\n\told.at = x.at"],
    ["push(all, more[0])", "let x = more[0]\n\tpush(all, x)", "put(all, more[0])", "for x in more { push(all, x) }", "insert(all, 0, more[0])", "all[0] = more[0]"],
]


def program(r, name):
    def version(k, body, deep):
        call = "step(all, more, old, i)" if not deep else "between(all, more, old, i)"
        rounds = r0
        return HEAD + f"""
fn step(all: [Node], more: [Node], old: Node, i: int) -> int {{
	{body}
	return {k}
}}

fn between(all: [Node], more: [Node], old: Node, i: int) -> int {{
	return step(all, more, old, i)
}}

fn version() -> int {{
	return {k}
}}

fn main() {{
	let all = [node(0)]
	let old = node(7)
	var since = 0
	var seen = 1
	for i in 1..3000 {{
		let more = [node(i)]
		let waste = map(range(0, 20), k => text(k*i))
		// new code never goes back to old code, and no function stays behind
		let v = version()
		if v < seen {{ print("SELFCHECK failed: the old code came back") }}
		seen = v
		let did = {call}
		if did < seen {{ print("SELFCHECK failed: old and new code together") }}
		seen = did
		if i == 3 {{ fs.copy("next", "{name}")? }}
		if seen == 1 {{ time.sleep(2) }} else {{ since++ }}
		for x in all {{ if !good(x) {{ print("SELFCHECK failed: all") }} }}
		if !good(old) || !good(more[0]) || len(waste) != 20 {{ print("SELFCHECK failed: old") }}
		if since > {rounds} {{
			print("done")
			return
		}}
	}}
	print("no reload")
}}
"""
    r0, deep = r.choice([5, 40, 150]), r.random() < 0.3
    how = r.random()
    a, b = r.sample(BODIES if how < 0.2 else r.choice(SAME), 2)
    if how > 0.75:
        a = r.choice(READS)
    return version(1, a, deep), version(2, b, deep)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hours", type=float, default=1.0)
    ap.add_argument("--active", action="store_true", help="--hours is active time (see clock.py), not wall-clock time")
    ap.add_argument("--count", type=int, help="this many programs")
    ap.add_argument("--seed", type=int, default=int(time.time()))
    ap.add_argument("--out", default=os.path.join(ROOT, "target", "hotfuzz"))
    ap.add_argument("--fledge", default=os.path.join(ROOT, "target", "release", "fledge"))
    a = ap.parse_args()
    clock.start()
    found = os.path.join(a.out, "findings")
    os.makedirs(found, exist_ok=True)
    st = {"worker": "hot", "inputs": 0, "findings": 0, "restart": 0, "reloaded": 0, "start": time.time()}
    fledge, work = os.path.abspath(a.fledge), tempfile.mkdtemp(prefix="hot-")
    while st["inputs"] < a.count if a.count else clock.goes_on(a.hours, not a.active, st["start"]):
        seed = a.seed * 1000 + st["inputs"]
        r = random.Random(seed)
        old, new = program(r, "p.fdg")
        mode = r.choice([[], [], ["--interpret"]])
        for _ in range(3):  # on a loaded machine the change can come later than the program waits: it counts if it happens each time
            for n, s in (("p.fdg", old), ("next", new)):
                with open(os.path.join(work, n), "w") as fh:
                    fh.write(s)
            rc, out, err = clock.run(["sh", "-c", 'cd "$0" && exec "$@"', work, fledge, "run", "--hot", *mode, "p.fdg"], timeout=60, env=ENV)
            if rc or out.split()[-2:] != [b"no", b"reload"]:
                break
        st["inputs"] += 1
        st["restart"] += rc == 75
        st["reloaded"] += rc == 0
        if rc not in (0, 75) or b"SELFCHECK" in out or rc == 0 and b"done" not in out:
            st["findings"] += 1
            with open(os.path.join(found, f"{seed}.fdg"), "w") as fh:
                fh.write(old + "\n// ---- edited to ----\n" + new)
            with open(os.path.join(found, f"{seed}.txt"), "w") as fh:
                fh.write(f"exit {rc} {' '.join(mode)}\n{out[-1500:].decode('utf-8', 'replace')}\n{err[-1500:].decode('utf-8', 'replace')}")
        with open(os.path.join(a.out, "stats.jsonl"), "a") as fh:
            fh.write(json.dumps(dict(st, now=time.time(), seconds=clock.active())) + "\n")
    print(json.dumps({k: st[k] for k in ("inputs", "restart", "reloaded", "findings")}))


if __name__ == "__main__":
    main()
