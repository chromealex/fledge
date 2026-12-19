#!/usr/bin/env python3
"""Differential fuzzer for loop nests, aimed at src/jam.rs: random nests over arrays of numbers.

    loops.py [--jobs 2] [--hours 1] [--seed N] [--out DIR] [--fledge PATH] [--asan-every 8]
    loops.py --print SEED        show the program of a seed
    loops.py --one FILE          run one program in every mode

Every program has several functions with a nest each, called with arrays of several sizes, also with the same array
for two parameters, with arrays that are too short, rows that are the same array, numbers that overflow, NaN,
infinities, -0.0 and denormals. After each call the bits of all arrays are hashed and printed. Modes: those of
run.py that matter here (the interpreter is the reference; release; every 8th time compiled, as by `run`, and asan), and
nojam, the release build with FLEDGE_NO_JAM=1. A program runs on with its next call after one that stops.
OUT/stats.jsonl counts the nests and the jams in them. The runner and the reducer are those of run.py.
"""
import argparse
import json
import os
import random
import re
import shutil
import signal
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import run  # noqa: E402
import reduce  # noqa: E402

MODES = ["release", "nojam"]
FLOATS = ["0.0", "-0.0", "1.0", "0.1", "-3.7", "1.0e300", "-1.0e300", "1.0e-310", "1.0e16", "7.25", "-1.0", "3.3333"]

HEAD = """use encoding
struct Mat {
	rows: int
	cols: int
	v: [f64]
}
struct Pt {
	p: f64
	q: f64
}
struct Seq {
	s: long
}
fn next(q: Seq) -> int {
	q.s = (q.s*1103515245+12345) % 2147483648
	return int(q.s/65536)
}
fn df(q: Seq, n: int, odd: bool) -> [f64] {
	let pool = [POOL]
	let o: [f64] = []
	for i in 0..n {
		let r = next(q)
		if odd && r%11 == 0 {
			push(o, pool[r/11%len(pool)])
		} else if odd && r%97 == 1 {
			push(o, 0.0/f64(r%2))
		} else {
			push(o, f64(r-9000)/(f64(r%7)+0.7))
		}
	}
	return o
}
fn dv(q: Seq, n: int) -> [Pt] {
	let o: [Pt] = []
	for i in 0..n {
		push(o, Pt { p: f64(next(q))/7.0, q: f64(next(q)) })
	}
	return o
}
fn ds(q: Seq, n: int) -> [f32] {
	let o: [f32] = []
	for i in 0..n {
		push(o, f32(f64(next(q)-9000)/3.1))
	}
	return o
}
fn dl(q: Seq, n: int) -> [long] {
	let o: [long] = []
	for i in 0..n {
		push(o, long(next(q))*long(next(q))*long(next(q)))
	}
	return o
}
fn di(q: Seq, n: int, big: bool) -> [int] {
	let o: [int] = []
	for i in 0..n {
		push(o, if_big(next(q)-16000, big))
	}
	return o
}
fn if_big(x: int, big: bool) -> int {
	if big && x%13 == 0 {
		return x*60000
	}
	return x%50
}
fn dr(q: Seq, n: int, m: int, odd: bool) -> [[f64]] {
	let o: [[f64]] = []
	for i in 0..n {
		push(o, df(q, m, odd))
	}
	return o
}
fn hf(a: [f64]) -> u64 {
	var h = u64(17)
	for x in a {
		h = h*u64(1099511628211)+bits(x)
	}
	return h
}
fn bits(x: f64) -> u64 {
	if x != x {
		return u64(1)
	}
	return encoding.f64_bits(x)
}
fn raw(a: [f64], b: [f64], c: [f64], d: [f64], g: [[f64]]) {
	var h = u64(17)
	for v in [[a, b, c, d], g] {
		for y in v {
			for x in y {
				h = h*u64(1099511628211)+encoding.f64_bits(x)
			}
		}
	}
	print($"raw {h}")
}
fn weight(i: int, j: int) -> f64 {
	let ij = i+j
	return 1.0/f64(ij*(ij+1)/2+i+1)
}
fn hs(a: [f32]) -> u64 {
	var h = u64(17)
	for x in a {
		h = h*u64(1099511628211)+encoding.f32_bits(f64(x))
	}
	return h
}
fn hl(a: [long]) -> u64 {
	var h = u64(17)
	for x in a {
		h = h*u64(1099511628211)+u64(x)
	}
	return h
}
fn hi(a: [int]) -> u64 {
	var h = u64(17)
	for x in a {
		h = h*u64(1099511628211)+u64(x)
	}
	return h
}
fn hr(a: [[f64]]) -> u64 {
	var h = u64(17)
	for r in a {
		h = h*u64(31)+hf(r)
	}
	return h
}
fn twice(x: f64) -> f64 {
	return x+x
}
""".replace("POOL", ", ".join(FLOATS))

# parameters of every function: name, type, maker and hash
PARAMS = [("a", "[f64]"), ("b", "[f64]"), ("c", "[f64]"), ("d", "[f64]"), ("s", "[f32]"), ("t", "[f32]"),
          ("l", "[long]"), ("p", "[long]"), ("x", "[int]"), ("y", "[int]"), ("g", "[[f64]]"), ("h", "[[f64]]"),
          ("m", "Mat"), ("w", "Mat"), ("v", "[Pt]")]
OF = {"f64": ["a", "b", "c", "d", "m.v", "w.v"], "f32": ["s", "t"], "long": ["l", "p"], "int": ["x", "y"]}


class Nest:
    """One function with a nest."""

    def __init__(self, r, name):
        self.r, self.name = r, name
        self.lines, self.ind = [], 1
        self.n = 0
        self.lets = []  # int variables in scope that indexes may use
        self.strange = r.random() < 0.15  # something that must stop the pass

    def put(self, s):
        self.lines.append("\t"*self.ind + s)

    def new(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def index(self, loops, kind=None):
        """An index into an array of about n*n items; loops are the variables, outermost first."""
        r = self.r
        u, j = loops[-2], loops[-1]
        o = loops[0]
        any_ = r.choice(loops)
        forms = [(8, f"{o}*n+{j}"), (8, f"{u}*n+{j}"), (5, f"{j}*n+{u}"), (5, f"{o}*n+{u}"), (5, j), (3, u), (2, o),
                 (1, f"{u}*n+{j}+1"), (1, f"{u}*n+{j}-1"), (1, f"{o}*n+{j}+k"), (1, f"(n-1-{u})*n+{j}"), (1, f"{u}*n+n-1-{j}"),
                 (1, f"{u}+{j}"), (1, f"2*{j}"), (1, f"{u}*k+{j}"), (1, f"{j}*k+{u}"), (1, f"{any_}-{u}"), (1, f"{u}*{j}"),
                 (1, f"({u}+k)*n+{j}"), (1, "k"), (1, "0"), (1, f"{u}*m.cols+{j}"), (1, f"{j}/2"), (1, f"{j}%3"), (1, f"n*n-1-{j}"),
                 (1, f"{u}*big+{j}"), (1, f"-{u}*n+k*n+{j}"), (1, f"int(q*long({u})+long({j}))")]
        forms += [(4, f"{v}+{j}") for v in self.lets]
        if kind == "j":
            forms = [(6, f"{o}*n+{j}"), (6, f"{u}*n+{j}"), (4, j), (1, f"{j}+k"), (1, f"n-1-{j}")]
        return r.choices([f[1] for f in forms], [f[0] for f in forms])[0]

    def item(self, t, loops, kind=None):
        r = self.r
        if t == "f64" and r.random() < 0.25:
            u, j = loops[-2], loops[-1]
            i, k = r.choice([(loops[0], j), (u, j), (j, u), (loops[0], u), (u, "k"), ("k", j), ("0", j)])
            return f"{r.choice('gh')}[{i}][{k}]"
        return f"{r.choice(OF[t])}[{self.index(loops, kind)}]"

    def lit(self, t):
        r = self.r
        if t == "f64":
            return r.choice(["0.5", "1.5", "-2.25", "3.0"])
        if t == "f32":
            return r.choice(["f32(0.5)", "f32(1.5)"])
        if t == "long":
            return r.choice(["long(3)", "long(-7)", "q"])
        return r.choice(["3", "-2", "1"])

    def value(self, t, loops, vs, depth=2):
        r = self.r
        k = r.random()
        mine = [v for v, vt in vs if vt == t]
        if depth == 0 or k < 0.3:
            if mine and r.random() < 0.5:
                return r.choice(mine)
            return self.item(t, loops) if r.random() < 0.75 else self.lit(t)
        if k < 0.85:
            op = r.choice(["*", "+", "-", "*", "+"] + (["/"] if t in ("f64", "f32") else ["&", "|", "^"] if t == "long" else []))
            if t == "int" and op == "*":
                return f"({self.value(t, loops, vs, 0)}%9*{r.randint(2, 5)})"
            return f"({self.value(t, loops, vs, depth-1)}{op}{self.value(t, loops, vs, depth-1)})"
        if t == "f64":
            return r.choice([f"sqrt({self.value(t, loops, vs, 0)})", f"abs({self.value(t, loops, vs, 0)})", f"f64({r.choice(loops)})",
                             f"min({self.value(t, loops, vs, 0)}, {self.value(t, loops, vs, 0)})", f"max({self.value(t, loops, vs, 0)}, 1.0)",
                             f"f64({self.item('int', loops)})", f"-{self.value(t, loops, vs, 0)}", "twice(1.5)" if self.strange else "2.0", f"weight({loops[-2]}, {loops[-1]})", f"weight({loops[-1]}, big)",
                             f"f64(({self.item('int', loops)}%9+{loops[-1]})*{loops[0]}-{loops[-2]})", f"v[{loops[-1]}].p", f"v[{loops[0]}].q"])
        if t == "long":
            return r.choice([f"long({r.choice(loops)})", f"-{self.value(t, loops, vs, 0)}", f"({self.value(t, loops, vs, 0)}<<3)"])
        return self.item(t, loops)

    def bound(self, loops, last):
        r = self.r
        o = loops[-1] if loops else None
        f = [(14, ("0", "n")), (2, ("1", "n")), (2, ("0", "n-1")), (1, ("k", "n")), (1, ("0", "k")), (1, ("0", "12")), (1, ("0", "3")), (1, ("0", "n+1")),
             (1, ("0", "len(x)")), (1, ("0", "m.rows")), (1, ("-2", "n")), (1, ("0", "n/2"))]
        if o:
            f += [(1, (o, "n")), (1, ("0", f"{o}+1")), (1, (f"{o}+1", "n"))]
        return r.choices([x[1] for x in f], [x[0] for x in f])[0]

    def odd(self, loops):
        """A statement that the pass must not move anything across."""
        r = self.r
        v = loops[-1]
        return r.choice([[f"if {v} == k {{", "\tbreak", "}"], [f"if {v}%5 == 2 {{", "\tcontinue", "}"], [f"if a[{v}] > 1.0 {{", "\tc[0] += 1.0", "}"],
                         ["g[0] = h[0]"], [f"if {v} == 5 && k == 2 {{", "\tpush(b, 1.0)", "}"], [f"if {v} == 3 && k == 1 {{", "\tprint(c[0])", "}"],
                         [f"if {v} == 2 {{", "\tg[k%3] = h[1]", "}"], ["tot += c[0]"], [f"assert {v} < 1000"], [f"let z9 = 100/({v}-k)"],
                         [f"var e9 = {v}", "while e9 > 3 {", "\te9 -= 3", "}"], ["m.v[0] += 1.0"], [f"if {v} == k {{", "\treturn", "}"], ["c[0] = twice(c[0])"]])

    def let_int(self, loops):
        if self.r.random() < 0.3:
            v = self.new("e")
            i = self.r.choice(loops)
            self.put(f"let {v} = {self.r.choice([f'{i}*n', f'{i}*n+k', f'({i}+1)*n', f'{i}*m.cols', f'{i}*2'])}")
            self.lets.append(v)

    def make(self):
        r = self.r
        depth = r.choice([2, 3, 3])
        names = ["i", "e", "j"] if depth == 3 else ["i", "j"]
        names = {"i": "i", "e": "o", "j": "j"} and [{"i": "i", "e": "o", "j": "j"}[x] for x in names]
        t = r.choice(["f64", "f64", "f64", "f64", "f32", "long", "int"])
        shape = r.choice(["axpy", "axpy", "sum", "sum", "mem", "free"])
        args = ", ".join(f"{n}: {ty}" for n, ty in PARAMS)
        self.lines.append(f"fn {self.name}({args}, n: int, k: int, q: long, big: int) {{")
        self.put("var tot = 0.0")
        loops, vs = [], []
        at = r.randint(0, depth-1) if self.strange else -1
        tail = []
        for d, v in enumerate(names):
            a, b = self.bound(loops, d == depth-1)
            self.put(f"for {v} in {a}..{b} {{")
            self.ind += 1
            loops.append(v)
            post = []
            if d == at and r.random() < 0.5:
                [self.put(x) for x in self.odd(loops)]
            if d < depth-1:
                two = loops if len(loops) > 1 else [loops[0], loops[0]]
                self.let_int(loops)
                if r.random() < 0.15:
                    z = self.new("r")
                    self.put(f"let {z} = {r.choice('gh')}[{v}]")
                    OF["f64"].append(z)
                    self.alias = getattr(self, "alias", []) + [z]
                if d == depth-2:
                    if shape == "sum":
                        s = self.new("s")
                        self.put(f"var {s} = {self.lit(t)}")
                        vs.append((s, t))
                        post.append(f"{self.item(t, two)} {r.choice(['=', '+='])} {s}")
                        if r.random() < 0.2 and t == "f64":
                            post.append(f"tot += {s}")
                    elif r.random() < 0.7:
                        x = self.new("f")
                        self.put(f"let {x} = {self.item(t, two)}")
                        vs.append((x, t))
                    if r.random() < 0.1:
                        post.append(f"{self.item(t, two)} = {self.value(t, two, vs, 1)}")
            if d == depth-1:
                if shape == "sum":
                    s = vs[0][0] if vs[0][0].startswith("s") else [x for x, _ in vs if x.startswith("s")][0]
                    self.put(f"{s} {r.choice(['+=', '+=', '-='])} {self.value(t, loops, vs)}")
                    if r.random() < 0.15:
                        self.put(f"{s} = {self.value(t, loops, vs, 1)}-{s}")
                else:
                    for _ in range(r.choice([1, 1, 1, 2, 3])):
                        w = self.item(t, loops, "j" if shape == "axpy" else None) if shape != "mem" else f"{r.choice(OF[t])}[{r.choice([loops[-2], loops[0], loops[0]+'*n+'+loops[-2]])}]"
                        if r.random() < 0.2:
                            x = self.new("f")
                            self.put(f"let {x} = {self.value(t, loops, vs, 1)}")
                            vs = vs + [(x, t)]
                        op = r.choice(["+=", "+=", "+=", "-=", "=", "*="]) if t != "int" else r.choice(["+=", "="])
                        self.put(f"{w} {op} {self.value(t, loops, vs)}")
            if d == at:
                [self.put(x) for x in self.odd(loops)]
            tail.append(post)
        for post in reversed(tail):
            # after the loop inside this one
            self.ind -= 1
            self.put("}")
            post_ = post
            if post_:
                i = len(self.lines)-1
                self.lines[i:i] = ["\t"*(self.ind+1)+x for x in post_]
        self.put("print(tot)")
        for z in getattr(self, "alias", []):
            OF["f64"].remove(z)
        self.lines.append("}")
        return "\n".join(self.lines) + "\n"


def make(seed, fledge=None):
    """The program of a seed. Its argument is the number of the first call to make; every call is a function."""
    r = random.Random(seed)
    nests = [Nest(r, f"nest{k}").make() for k in range(r.randint(12, 20))]
    calls = [call(r, n, r.random() < 0.4) for n in nests for _ in range(4)]
    out = [HEAD] + nests
    for k, c in enumerate(calls):
        out += [f"fn call{k}() {{", f'\tprint("call {k}")', f"\tlet r = Seq {{ s: long({r.randint(1, 10**6)}) }}"] + [x[1:] for x in c] + ["}"]
    out += ["fn main() {", "\tlet first = int(args()[0])"]
    for k in range(len(calls)):
        out += [f"\tif first <= {k} {{", f"\t\tcall{k}()", "\t}"]
    return "\n".join(out + ["}"]) + "\n"


def call(r, nest, bad):
    """The lines of a call of a nest with new arrays. `bad`: with some that are too short, or numbers too large."""
    n = r.choice([0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 13, 16, 17, 21, 24])
    sq = (n+2)*(n+3)*2+60
    short = lambda: max(0, n*n-r.randint(0, n+1)) if bad and r.random() < 0.3 else sq
    odd = "true" if r.random() < 0.3 else "false"
    big = "true" if bad and r.random() < 0.3 else "false"
    out = []
    for p, ty in PARAMS:
        e = {"[f64]": f"df(r, {short()}, {odd})", "[f32]": f"ds(r, {short()})", "[long]": f"dl(r, {short()})", "[int]": f"di(r, {short()}, {big})",
             "[[f64]]": f"dr(r, {n+14 if not bad else max(0, n-r.randint(-2, 1))}, {n+14 if not bad else max(0, n+r.randint(-1, 3))}, {odd})",
             "[Pt]": f"dv(r, {short() if bad else sq})", "Mat": f"Mat {{ rows: {n}, cols: {n+r.randint(0, 2)}, v: df(r, {sq}, {odd}) }}"}[ty]
        out.append(f"\t\tlet {p} = {e}")
    if n > 2 and r.random() < 0.15:
        out.append(f"\t\tg[{r.randint(0, n-1)}] = {r.choice('gh')}[{r.randint(0, n-1)}]")
    if bad and n > 2 and r.random() < 0.3:
        out.append(f"\t\tg[{r.randint(0, n-1)}] = df(r, {r.randint(0, n)}, false)")
    a = {p: p for p, _ in PARAMS}
    if r.random() < 0.35:
        p, o = r.choice([("a", "c"), ("b", "c"), ("c", "d"), ("s", "t"), ("l", "p"), ("x", "y"), ("g", "h"), ("a", "m.v"), ("c", "w.v"), ("m", "w"), ("a", "b")])
        a[p] = o
    k1 = r.choice([0, 1, 2, 3]) if not bad else r.choice([0, 1, 4, n, -1, 1000])
    q = r.choice([n, n, 1, 2]) if not bad else r.choice([n, 2**40, -3])
    bg = r.choice([n, n, 1, n+1]) if not bad else r.choice([2**31-1, 2**29, -n, n])
    name = nest[3:nest.index("(")]
    out.append(f"\t\t{name}({', '.join(a[p] for p, _ in PARAMS)}, {n}, {k1}, long({q}), {bg})")
    for h, ps in (("f", "abcd"), ("s", "st"), ("l", "lp"), ("i", "xy"), ("r", "gh")):
        out.append("\t\tprint($\"" + " ".join("{h%s(%s)}" % (h, p) for p in ps) + "\")")
    out.append("\t\traw(a, b, c, d, g)")
    out.append("\t\tprint($\"{hf(m.v)} {hf(w.v)}\")")
    return out


def outcome(rc, out, err, old=run.outcome):
    """run.outcome with the place of the error, which is in "at"."""
    o = old(rc, out, err)
    at = re.search(rb'"runtime_error":.*"at":"([^"]*)"', err)
    return o[:3] + (at.group(1).decode(),) if at and len(o) == 4 else o


run.outcome = outcome


def chain(cmd, env=None):
    """Runs all calls: after one that stops with an error the program starts again with the next one. The outcome
    has the output and the error of each."""
    out, first, stops = b"", 0, 0
    while True:
        o = run.outcome(*run.sh(cmd + [str(first)], env=env))
        if len(o) != 4:
            return o, stops
        out += o[1] + f"exit {o[0]} {o[2]} at {o[3]}\n".encode()
        last = [l for l in o[1].split(b"\n") if l.startswith(b"call ")]
        if o[0] != 101 or not last:
            return (o[0], out, None, None), stops
        first, stops = int(last[-1][5:]) + 1, stops + 1


class Runner(run.Runner):
    jams = stops = 0

    def run(self, src, modes, asan=False):
        p = run.write_files(src, self.w)
        rc, out, err = run.sh([self.f, "check", p])
        if rc != 0:
            if rc == 1 and b'"ok":false' in out:
                return None, out.decode("utf-8", "replace")
            return {"check": ("crash", rc, (out + err).decode("utf-8", "replace")[-600:])}, None
        res = {}
        # run.differs compares with "jit": the reference here is the interpreter
        res["jit"], self.stops = chain([self.f, "run", "--interpret", p])
        if "compiled" in modes:
            res["compiled"], _ = chain([self.f, "run", p])
        for m in ("release", "nojam"):
            b, c = os.path.join(self.w, m), os.path.join(self.w, m + ".c")
            env = dict(run.ENV, FLEDGE_NO_JAM="1") if m == "nojam" else run.ENV
            rc, out, err = run.sh([self.f, "build", "--release", "--emit-c", c, p, "-o", b], env=env, timeout=300)
            res[m] = chain([b])[0] if rc == 0 else ("build failed", (out + err)[-600:])
            if m == "release" and rc == 0:
                self.jams = len(re.findall(r"/\* jam \d", open(c).read()))
        if asan and res["release"][0] != "build failed":
            b = os.path.join(self.w, "asan")
            rc, out, err = run.sh(["clang", "-O1", "-g", "-fwrapv", "-fno-math-errno", "-ffp-contract=off", "-w", "-fsanitize=address,undefined",
                                   "-fno-sanitize-recover=all", os.path.join(self.w, "release.c"), "-o", b, "-lm", "-pthread"], timeout=300)
            if rc == 0:
                res["asan"] = chain([b], dict(run.ENV, ASAN_OPTIONS="detect_leaks=0"))[0]
        # which of two NaNs an operation gives differs between compilers, but not with and without jamming
        if len(res["release"]) == 4 and len(res["nojam"]) == 4 and res["release"][1] != res["nojam"][1]:
            res["release"] = res["release"][:1] + (b"differs from nojam\n" + res["release"][1],) + res["release"][2:]
        for m, o in res.items():
            if len(o) == 4:
                res[m] = (o[0], b"\n".join(l for l in o[1].split(b"\n") if not l.startswith(b"raw "))) + o[2:]
        return res, None


def worker(k, args, deadline):
    os.nice(10)
    work = tempfile.mkdtemp(prefix=f"loops{k}-")
    r = Runner(args.fledge, work)
    st = {"worker": k, "programs": 0, "nests": 0, "jams": 0, "calls": 0, "errors": 0, "asan": 0, "findings": 0, "start": time.time()}
    last, seed = time.time(), args.seed + k
    while time.time() < deadline:
        seed += args.jobs
        src = make(seed)
        asan = args.asan_every > 0 and (seed // args.jobs) % args.asan_every == 0
        res, rej = r.run(src, MODES + (["compiled"] if asan else []), asan)
        if res is None:
            st["rejected"] = st.get("rejected", 0) + 1
            with open(os.path.join(args.out, "rejected.fdg"), "w") as fh:
                fh.write(src + "\n/*\n" + rej + "\n*/\n")
            continue
        st["programs"] += 1
        st["nests"] += src.count("\nfn nest")
        st["jams"] += r.jams
        st["asan"] += "asan" in res
        st["calls"] += src.count("\nfn call")
        st["errors"] += r.stops
        bad = run.differs(res)
        if bad and all(res[m][0] == "timeout" for m in bad):
            bad = []
        if bad:
            st["findings"] += 1
            args.no_reduce = False
            run.save(args, seed, src, res, bad, r)
        if time.time() - last > 60:
            run.log_stats(args, st)
            last = time.time()
    run.log_stats(args, st)
    shutil.rmtree(work, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--hours", type=float, default=1.0)
    ap.add_argument("--seed", type=int, default=int(time.time())*1000)
    ap.add_argument("--out", default=os.path.join(run.ROOT, "target", "loopfuzz"))
    ap.add_argument("--fledge", default=os.path.join(run.ROOT, "target", "release", "fledge"))
    ap.add_argument("--asan-every", type=int, default=8)
    ap.add_argument("--print", type=int)
    ap.add_argument("--one")
    args = ap.parse_args()
    args.fledge = os.path.abspath(args.fledge)
    if args.print is not None:
        return print(make(args.print), end="")
    if args.one:
        work = tempfile.mkdtemp(prefix="loops-one-")
        r = Runner(args.fledge, work)
        res, rej = r.run(open(args.one).read(), MODES, True)
        print(rej if res is None else run.show(res) + f"\njams: {r.jams}\ndiffers: {run.differs(res)}")
        return shutil.rmtree(work, ignore_errors=True)
    os.makedirs(args.out, exist_ok=True)
    deadline = time.time() + args.hours*3600
    pids = []
    for k in range(args.jobs):
        pid = os.fork()
        if pid == 0:
            os.setpgid(0, 0)
            try:
                worker(k, args, deadline)
            finally:
                os._exit(0)
        pids.append(pid)
    # a benchmark of shared job slots runs alone: the workers and what they started stop meanwhile
    bench = os.path.join(os.environ.get("JOB_ROOT", "/tmp/fledge-jobs"), "bench")
    stopped = False
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    try:
        while pids:
            if os.path.isdir(bench) != stopped:
                stopped = not stopped
                for p in pids:
                    os.killpg(p, signal.SIGSTOP if stopped else signal.SIGCONT)
            time.sleep(1)
            pids = [p for p in pids if os.waitpid(p, os.WNOHANG)[0] == 0]
    finally:
        for p in pids:
            os.killpg(p, signal.SIGCONT)
            os.killpg(p, signal.SIGKILL)


if __name__ == "__main__":
    main()
