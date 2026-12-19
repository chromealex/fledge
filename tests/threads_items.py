#!/usr/bin/env python3
"""What parts of `parallel for e in es` may store in their items (spec/concurrency.md, "Items changed in place"). BAD: while a
part stores a text, an array or a struct in its item, another part reads or changes it: must not compile (FDG0011). OK: must
compile and give the same with 1 and 28 threads.
Usage: tests/threads_items.py FLEDGE"""
import os, re, subprocess, sys, tempfile

PROGRAM = '''struct Team {
	name: str
	n: int
	boss: Ent?
}
struct Ent {
	x: int
	s: str
	xs: [int]
	team: Team
	target: Ent?
	subs: [Ent]
	m: {int: str}
}
struct World {
	es: [Ent]
	note: str
}
fn text(i: int) -> str { return "text number "+str(i)+" that is long enough" }
fn mk(i: int, t: Team) -> Ent { return Ent { x: i, s: text(i), xs: [i, i+1], team: t, target: none, subs: [], m: {1: text(i)} } }
fn all(es: [Ent]) -> int {
	var n = 0
	for e in es { n += len(e.s)+len(e.xs) }
	return n
}
fn other(es: [Ent], e: Ent) -> str { return es[(e.x+1)%len(es)].s }
fn name(e: Ent) -> str {
	if let t = e.target { return t.s }
	return ""
}
fn set(e: Ent, v: str) { e.s = v }
fn sets(a: Ent, b: Ent) {
	a.s = b.s
	a.xs = b.xs
}
fn main() {
	let red = Team { name: "red", n: 0, boss: none }
	let es = map(range(0, 400), i => mk(i, red))
	for i in 0..400 { es[i].target = es[(i+7)%400] }
	let pairs = map(range(0, 200), i => es[i])
	let ws = World { es: es, note: "" }
	let byid = {0: es[0], 1: es[1]}
	let out = array(400, 0)
	let fs = map(es, e => e)
	let before: fn() -> int = () => len(es[0].s)
BODY
	print(len(es[3].s)+out[5]+all(es))
	var sum = 0
	for e in es { sum += len(e.s)*(e.x+1)+len(e.xs)+len(e.team.name)+len(name(e)) }
	print(sum)
}
'''
BAD = {
    'reads the next item (text)': 'e.s = es[(e.x+1)%400].s',
    'by a function': 'e.s = other(es, e)',
    'reads all': 'e.s = str(all(es))',
    'reads target.s': 'if let t = e.target { e.s = t.s+"." }',
    'target by function': 'e.s = name(e)+"."',
    'through world': 'e.s = ws.es[0].s+"."',
    'through a map': 'e.s = byid[1].s+"."',
    'through a copy of the list': 'e.s = fs[(e.x+1)%400].s+"."',
    'array of the next': 'e.xs = es[(e.x+1)%400].xs',
    'stores only, others read xs': 'e.xs = [1]\nlet n = len(es[0].xs)',
    'reads target while target moves': 'if let t = e.target { e.target = t.target }',
    'two items to a function': 'if let t = e.target { sets(e, t) }',
    'changes the target': 'if let t = e.target { set(t, "a") }',
    'team.name': 'e.team.name = text(e.x)',
    'sub item': 'e.subs = [es[0]]\ne.subs[0].s = text(1)',
    'interpolation': 'e.s = $"{es[0].s}!"',
    'nested loop over all': 'e.s = text(1)\nparallel for q in es { let n = len(q.s) }',
    'closure reads all': 'let f: fn() -> int = () => len(es[0].s)\ne.s = str(f())',
    'closure made before the loop': 'e.s = str(before())',
    'a copy of the items of another': 'e.s = str(len(copy(es[0].xs)))\ne.xs = [2]',
}
OK = {
    'own text': 'e.s = text(e.x)',
    'own from own': 'e.s = e.s+"."\ne.xs = [len(e.s)]',
    'target to a new one': 'e.target = es[(e.x+3)%400]',
    'shared team': 'e.team = red',
    'number of the next, text of own': 'e.s = text(es[(e.x+1)%400].x)',
    'new team': 'e.team = Team { name: text(e.x), n: 1, boss: e }',
    'set by function': 'set(e, text(e.x))',
    'text of another field': 'e.s = e.team.name',
    'map anew': 'e.m = {1: text(e.x)}',
}
fledge = sys.argv[1]
tmp = tempfile.TemporaryDirectory()
at = os.path.join(tmp.name, 'items.fdg')
bad = 0


def put(body):
    lines = ['parallel for e in es {'] + ['\t' + l for l in body.split('\n')] + ['}']
    with open(at, 'w') as f:
        f.write(PROGRAM.replace('BODY', '\n'.join('\t' + l for l in lines)))


for name, body in BAD.items():
    put(body)
    out = subprocess.run([fledge, 'check', at], capture_output=True, text=True).stdout
    if '"code":"FDG0011"' not in out or re.search(r'"code":"FDG(?!0011)', out):
        print(f'FAIL {name} is accepted: {out[:300]}')
        bad = 1
for name, body in OK.items():
    put(body)
    for mode in [], ['--interpret']:
        got = []
        for n in '1', '28':
            r = subprocess.run([fledge, 'run'] + mode + [at], capture_output=True, text=True, env=dict(os.environ, FLEDGE_THREADS=n))
            got.append(r.stdout + r.stderr if r.returncode else r.stdout)
            if r.returncode:
                print(f'FAIL {name} {mode}, {n} threads: {got[-1][:300]}')
                bad = 1
        if got[0] != got[1]:
            print(f'FAIL {name} {mode}: {got[0][:100]} with 1 thread, {got[1][:100]} with 28')
            bad = 1
sys.exit(bad)
