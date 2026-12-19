#!/usr/bin/env python3
"""Slots (spec/concurrency.md): in `parallel for i in 0..n { a[i] = ... }` nothing else may read the array a while the parts
write it. SLOTS_BAD: a function value made before the loop reads it: must not compile (FDG0011). SLOTS_OK: must compile and
give the same with 1 and 28 threads.
Usage: tests/threads_slots.py FLEDGE"""
import os, re, subprocess, sys, tempfile

# What stands before the functions, between `let a` and the loop, in the loop, and after it in a loop around both; T is the
# type of the items, which are numbers or texts.
NEXT = 'let f: fn(int) -> T = i => a[(i+1)%n]'
SLOTS_BAD = {
    'function value': ('', NEXT, 'a[i] = f(i)'),
    'function value, array read before': ('', 'let c = count(a, x => x == a[0])\n' + NEXT, 'if c >= 0 { a[i] = f(i) }'),
    'function value, array read after it': ('', NEXT + '\nlet c = count(a, x => x == a[0])', 'if c >= 0 { a[i] = f(i) }'),
    'in another function value': ('', NEXT + '\nlet g: fn(int) -> T = i => f(i)', 'a[i] = g(i)'),
    'in a struct': ('struct Box { f: fn(int) -> T }', NEXT + '\nlet b = Box { f: f }', 'a[i] = b.f(i)'),
    'made in a struct': ('struct Box { f: fn(int) -> T }', 'let b = Box { f: i => a[(i+1)%n] }', 'a[i] = b.f(i)'),
    'in an array': ('fn run(f: fn(int) -> T, i: int) -> T { return f(i) }', 'let fs: [fn(int) -> T] = [i => a[(i+1)%n]]', 'a[i] = run(fs[0], i)'),
    'given on': ('fn id(f: fn(int) -> T) -> fn(int) -> T { return f }', 'let g = id(i => a[(i+1)%n])', 'a[i] = g(i)'),
    'made by a function': ('fn mk(a: [T]) -> fn(int) -> T { return i => a[(i+1)%len(a)] }', 'let g = mk(a)', 'a[i] = g(i)'),
    'run by a function of the body': ('fn run(f: fn(int) -> T, i: int) -> T { return f(i) }', NEXT, 'a[i] = run(f, i)'),
    'made in map': ('fn id(f: fn(int) -> T) -> fn(int) -> T { return f }', 'let fs = map(range(0, 2), k => id(i => a[(i+k)%n]))\nlet g = fs[1]', 'a[i] = g(i)'),
}
SLOTS_LATER = {
    'function value of the round before': ('', 'var f: fn(int) -> T = i => item(i)', 'a[i] = f(i)', 'f = i => a[(i+1)%n]'),
}
SLOTS_OK = {
    'read by built-ins': ('', 'let b = map(range(0, n), i => a[(i+1)%n])\nlet c = count(a, x => x == a[0])', 'if c > 0 { a[i] = b[i] }'),
    'items before': ('', 'var c = 0\nfor x in a { if x == a[0] { c += 1 } }', 'if c > 0 { a[i] = item(i+c) }'),
}
fledge = sys.argv[1]
tmp = tempfile.TemporaryDirectory()
at = os.path.join(tmp.name, 'slots.fdg')
bad = 0


def slots(t, top, before, loop, after=''):
    tab = lambda b, k: ''.join('\t' * k + l + '\n' for l in b.split('\n') if l)
    k = 2 if after else 1
    inner = tab('parallel for i in 0..n {', k) + tab(loop, k + 1) + tab('}', k) + tab(after, k)
    if after:
        inner = '\tfor k in 0..3 {\n' + inner + '\t}\n'
    item = 'i*2' if t == 'int' else '"text number "+str(i)+" that is long enough"'
    text = f'{top}\nfn item(i: int) -> T {{ return {item} }}\nfn main() {{\n\tlet n = 4000\n\tlet a = map(range(0, n), i => item(i))\n{tab(before, 1)}{inner}'
    text += '\tvar s = 0\n\tfor i in 0..n { s = (s*31+len(str(a[i]))+i)%1000003 }\n\tprint(s)\n\tprint(str(a[1])+str(a[n-1]))\n}\n'
    with open(at, 'w') as f:
        f.write(re.sub(r'\bT\b', t, text))


def refused(name):
    global bad
    out = subprocess.run([fledge, 'check', at], capture_output=True, text=True).stdout
    if '"code":"FDG0011"' not in out or re.search(r'"code":"FDG(?!0011)', out) or not re.search(r'not a fresh array \(line \d+ gives', out):
        print(f'FAIL {name} is accepted: {out[:300]}')
        bad = 1


def same(name):
    global bad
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


# the array itself kept for the next round (of numbers it is allowed: such a loop runs in order)
slots('str', '', 'var b = ["x"]', 'a[i] = b[(i+1)%len(b)]', 'b = a')
refused('slots of str, array of the round before')
for t in 'int', 'str':
    for name, form in [*SLOTS_BAD.items(), *SLOTS_LATER.items()]:
        slots(t, *form)
        refused(f'slots of {t}, {name}')
    for name, form in SLOTS_OK.items():
        slots(t, *form)
        same(f'slots of {t}, {name}')
sys.exit(bad)
