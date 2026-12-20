#!/usr/bin/env python3
"""Random test of `array(n, x)` (spec/values.md): what is written new in x is new in each place, names and results of
calls are shared. Each program is made twice from the same random choices: once with `array(n, x)`, once with the calls
of x in `let` lines before and `map(range(0, n), _ => x)`. Both must print the same after the same random changes, in
`run`, `run --interpret` and, with --release, as a release build.
Usage: tools/arrayfuzz.py --fledge PATH [--count 300] [--seed 1] [--release] [--out DIR]"""
import argparse, os, random, re, subprocess, sys, tempfile

HEAD = '''struct S {
	n: int
	xs: [int]
	rs: [[int]]
}

struct P {
	s: S
	m: {str: [int]}
	o: [int]?
	v: V
}

value struct V {
	a: int
	b: int
}

var ticks = 0

fn tick() -> int {
	ticks += 1
	return ticks
}

fn made(k: int) -> [int] {
	ticks += 10
	return [k, ticks]
}

fn smade(k: int) -> S {
	ticks += 100
	return S { n: k, xs: [ticks], rs: [] }
}

fn vmade() -> V {
	ticks += 1000
	return V { a: ticks, b: 0 }
}

'''
I, A, AA, S, P, M, O, V, AS, AP = 'int', '[int]', '[[int]]', 'S', 'P', '{str: [int]}', '[int]?', 'V', '[S]', '[P]'


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.k = 0

    def call(self, text):
        """A call: in the second program a name that was set before."""
        self.lets.append(text)
        return (text, f'c{len(self.lets) - 1}')

    def new(self, t):
        """The call or name t, which must not stand in array(n, ...) as it is (FDG0032), as a copy."""
        return tuple('S { n: gs.n, xs: copy(gs.xs), rs: gs.rs }' if x == 'gs' else f'copy({x})' for x in t)

    def whole(self, t, d):
        """An expression for array(n, ...) itself."""
        x = self.expr(t, d)
        return self.new(x) if re.fullmatch(r'g(a|aa|s|m)', x[0]) else x

    def pair(self, f, *parts):
        return (f(*[p[0] for p in parts]), f(*[p[1] for p in parts]))

    def array(self, item):
        """array(k, item) further in: its item in the second program is written with map."""
        n = self.r.randrange(3)
        return (f'array({n}, {item[0]})', f'map(range(0, {n}), _ => {item[1]})')

    def expr(self, t, d):
        r, e = self.r, lambda t: self.expr(t, d - 1)
        if d <= 0 or r.random() < .2:
            if t in (A, AA, S, M) and r.random() < .6:
                return (f'g{"a" if t == A else "aa" if t == AA else "s" if t == S else "m"}',) * 2
        if t == I:
            return r.choice([lambda: (str(r.randrange(9)),) * 2, lambda: self.call('tick()'), lambda: ('len(ga)',) * 2])()
        if t == A:
            k = r.randrange(6)
            if k == 0:
                size = r.randrange(3)
                # The reference map may have no type hint for an empty row (seed 14118).
                if not size: return ('[]', 'range(0, 0)')
                return self.pair(lambda *x: '[' + ', '.join(x) + ']', *[e(I) for _ in range(size)])
            if k == 1: return self.array(e(I))
            if k == 2: return ('copy(ga)',) * 2
            if k == 3: return self.new(self.call(f'made({r.randrange(9)})'))
            if k == 4: return (f'map(range(0, {r.randrange(3)}), i => i*2)',) * 2
            return ('ga[0..1]',) * 2
        if t == AA:
            k = r.randrange(4)
            if k == 0: return self.pair(lambda *x: '[' + ', '.join(x) + ']', *[e(A) for _ in range(r.randrange(1, 3))])
            if k == 3: return ('map(range(0, 2), i => [i, 1])',) * 2
            return self.array(self.whole(A, d - 1))
        if t == S:
            if r.random() < .2: return self.pair('S {{ n: {}, xs: ga, rs: [copy({})] }}'.format, self.call(f'smade({r.randrange(9)}).n'), self.call('smade(1).xs'))
            return self.pair('S {{ n: {}, xs: {}, rs: {} }}'.format, e(I), e(A), e(AA))
        if t == M:
            return self.pair('{{"a": {}, "b": {}}}'.format, e(A), e(A))
        if t == O:
            return e(A) if r.random() < .8 else ('none',) * 2
        if t == V:
            if r.random() < .3: return self.call('vmade()')
            return ('gv',) * 2 if r.random() < .4 else self.pair('V {{ a: {}, b: {} }}'.format, e(I), e(I))
        if t == P:
            return self.pair('P {{ s: {}, m: {}, o: {}, v: {} }}'.format, e(S), e(M), e(O), e(V))
        return self.pair(lambda *x: '[' + ', '.join(x) + ']', *[e(t[1:-1]) for _ in range(2)]) if r.random() < .5 else self.array(self.whole(t[1:-1], d - 1))

    def change(self, p, t):
        """Lines that change something inside the value at path p of type t, if there is something."""
        r = self.r
        self.k += 1
        n = self.k
        if t[0] == '[' and t[-1] == ']':
            u = t[1:-1]
            if u == I:
                return r.choice([f'push({p}, {n})', f'if len({p})>0 {{\n\t{p}[0] = {n}\n\t}}'])
            return f'if len({p})>{(i := r.randrange(2))} {{\n\t{self.change(f"{p}[{i}]", u)}\n\t}}'
        if t == S: return r.choice([f'{p}.n = {n}', self.change(p + '.xs', A), self.change(p + '.rs', AA), f'{p}.xs = [{n}]'])
        if t == P: return r.choice([self.change(p + '.s', S), self.change(p + '.m', M), self.change(p + '.o', O), f'{p}.v.b = {n}'])
        if t == M: return r.choice([self.change(f'{p}["a"]', A), self.change(f'{p}["b"]', A), f'{p}["c"] = [{n}]'])
        if t == O: return f'if let x{n} = {p} {{\n\t{self.change(f"x{n}", A)}\n\t}}'
        return f'{p}.b = {n}'

    def show(self, p, t):
        if t == I: return f'str({p})'
        if t[0] == '[' and t[-1] == ']':
            self.k += 1
            x = f'y{self.k}'
            return f'"["+join(map({p}, {x} => {self.show(x, t[1:-1])}), " ")+"]"'
        return {S: 'ss', P: 'ps', M: 'ms', V: 'vs'}[t] + f'({p})'

    def program(self):
        r, out = self.r, ([], [])
        body = []
        for j in range(r.randrange(1, 4)):
            t = r.choice([A, AA, S, P, M, O, V, AS, AP, '[[[int]]]'])
            n = r.randrange(0, 4)
            self.lets = []
            x = self.whole(t, r.randrange(1, 5))
            full = f'[{t}]'
            out[0].append(f'let a{j}: {full} = array({n}, {x[0]})')
            out[1].extend(f'let c{j}_{k} = {c}' for k, c in enumerate(self.lets))
            y = x[1]
            y = re.sub(r'\bc(\d+)\b', lambda m: f'c{j}_{m[1]}', y)
            out[1].append(f'let a{j}: {full} = map(range(0, {n}), _ => {y})')
            same = []
            for _ in range(r.randrange(1, 7)):
                if n:
                    same.append(self.change(f'a{j}[{r.randrange(n)}]', t))
            if t != O:
                same.append(f'print({self.show(f"a{j}", full)})')
            else:
                same.append(f'for z in a{j} {{\n\tif let q = z {{\n\tprint({self.show("q", A)})\n\t}}\n\t}}')
            same.append('print(ticks)')
            for o in out: o.extend(same)
        tail = ['print($"{aas(gaa)} {ai(ga)} {ss(gs)} {ms(gm)} {vs(gv)}")']
        shows = '''fn ai(a: [int]) -> str {
	return "["+join(map(a, x => str(x)), " ")+"]"
}

fn aas(a: [[int]]) -> str {
	return join(map(a, x => ai(x)), "")
}

fn ss(s: S) -> str {
	return $"S{s.n} {ai(s.xs)} {aas(s.rs)}"
}

fn ms(m: {str: [int]}) -> str {
	return join(map(keys(m), k => k+ai(m[k])), " ")
}

fn vs(v: V) -> str {
	return $"V{v.a},{v.b}"
}

fn ps(p: P) -> str {
	var o = "none"
	if let x = p.o {
		o = ai(x)
	}
	return $"P({ss(p.s)} {ms(p.m)} {o} {vs(p.v)})"
}

'''
        pre = ['let ga = [1, 2]', 'let gaa = [[3], [4, 5]]', 'let gs = S { n: 6, xs: [7], rs: [[8]] }', 'let gm = {"a": [9], "b": [10]}', 'let gv = V { a: 11, b: 12 }']
        return [HEAD + shows + 'fn main() {\n\t' + '\n\t'.join(pre + o + tail) + '\n}\n' for o in out]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--fledge', default='target/release/fledge')
    ap.add_argument('--count', type=int, default=300)
    ap.add_argument('--seed', type=int, default=1)
    ap.add_argument('--release', action='store_true')
    ap.add_argument('--out')
    a = ap.parse_args()
    fledge = os.path.abspath(a.fledge)
    out = a.out or tempfile.mkdtemp()
    os.makedirs(out, exist_ok=True)
    bad = ran = attempted = 0

    def run(cmd):
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=120)
        return p.returncode, p.stdout, p.stderr[:600]

    for seed in range(a.seed, a.seed + a.count):
        attempted += 1
        two = Gen(seed).program()
        files = [os.path.join(out, f'{seed}{x}.fdg') for x in 'ab']
        for f, t in zip(files, two):
            open(f, 'w').write(t)
        want = run([fledge, 'run', '--interpret', files[1]])
        got = {'run map': run([fledge, 'run', files[1]]), 'run': run([fledge, 'run', files[0]]), 'interpret': run([fledge, 'run', '--interpret', files[0]])}
        if a.release:
            exe = os.path.join(out, 'exe')
            b = run([fledge, 'build', '--release', files[0], '-o', exe])
            got['release'] = run([exe]) if b[0] == 0 else b
        wrong = [k for k, g in got.items() if g[:2] != want[:2]]
        ran += want[0] == 0
        if wrong or want[0] not in (0, 101):
            bad += 1
            print(f'seed {seed}: {", ".join(wrong) or "does not run"}: {files[0]}\n  want {want}\n  got  {got[wrong[0]] if wrong else ""}'[:1500])
            if bad > 9:
                break
        elif not a.out:
            for f in files:
                os.remove(f)
    print(f'{attempted} programs, {ran} ran to the end, {bad} wrong')
    sys.exit(bad > 0)


main()
