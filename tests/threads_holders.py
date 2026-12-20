#!/usr/bin/env python3
"""A part of `parallel for` that stores into an item through another value that holds it must not compile: two parts may
hold the same item. Each way to hold it, with an item of its own (`es[i]`) and with one that several parts get (`es[i%3]`).
Usage: tests/threads_holders.py FLEDGE"""
import os, re, subprocess, sys, tempfile

PROGRAM = '''struct Ent {
	x: int
	s: str
	subs: [Ent]
}
struct Box[A] {
	v: A
}
struct Own {
	v: Ent
}
enum Has {
	Nix
	It(Ent)
}
fn none_yet() -> Ent { return Ent { x: 0, s: "", subs: [] } }
fn keep(o: Own) { o.v.s = str(o.v.x) }
fn wrap(e: Ent) -> Own { return Own { v: e } }
fn fill(l: [Ent]) { for x in l { x.s = str(x.x) } }
fn inside(e: Ent) {
	let b = Own { v: e }
	b.v.s = str(e.x)
}
fn main() {
	let es = map(range(0, 40), i => Ent { x: i, s: "", subs: [] })
	parallel for i in 0..40 {
		let e = es[ITEM]
BODY
	}
	print(len(es))
}
'''
WAYS = {
    'generic struct': 'let b = Box { v: e }\nb.v.s = str(e.x)',
    'struct': 'let b = Own { v: e }\nb.v.s = str(e.x)',
    'array': 'let b = [e]\nb[0].s = str(e.x)',
    'map': 'let b = {1: e}\nb[1].s = str(e.x)',
    'loop over an array': 'for x in [e] { x.s = str(x.x) }',
    'pushed': 'let b: [Ent] = []\npush(b, e)\nb[0].s = str(e.x)',
    'field set later': 'let b = Own { v: none_yet() }\nb.v = e\nb.v.s = str(e.x)',
    'enum': 'let h = Has.It(e)\nmatch h {\n\tNix => {}\n\tIt(x) => { x.s = str(x.x) }\n}',
    'optional': 'let o: Ent? = e\nif let x = o { x.s = str(x.x) }',
    'function gets it': 'keep(Own { v: e })',
    'function gives it': 'let b = wrap(e)\nb.v.s = str(e.x)',
    'function gets an array': 'fill([e])',
    'function makes it': 'inside(e)',
    'its own type': 'let r = Ent { x: 1, s: "", subs: [e] }\nr.subs[0].s = str(e.x)',
    'slice': 'for x in es[i..i+1] { x.s = str(x.x) }',
    'filter': 'for x in filter(es, q => q.x == i) { x.s = str(x.x) }',
    'map()': 'let l = map([e], q => q)\nl[0].s = str(e.x)',
    'two holders': 'let b = Box { v: [Own { v: e }] }\nb.v[0].v.s = str(e.x)',
}
fledge = sys.argv[1]
tmp = tempfile.TemporaryDirectory()
at = os.path.join(tmp.name, 'holder.fdg')
bad = 0
for name, body in WAYS.items():
    for item in 'i', 'i%3':
        with open(at, 'w') as f:
            f.write(PROGRAM.replace('BODY', '\n'.join('\t\t' + l for l in body.split('\n'))).replace('ITEM', item))
        out = subprocess.run([fledge, 'check', at], capture_output=True, text=True).stdout
        if set(re.findall(r'"code":"(FDG\d+)"', out)) - {'FDG0011', 'FDG0012'} or '"code":"FDG0011"' not in out:
            print(f'FAIL {name}, {item}: {out[:400]}')
            bad = 1
sys.exit(bad)
