#!/usr/bin/env python3
"""Compiler fuzzer: programs that put features of the language inside each other.

    combofuzz.py [--hours 1] [--programs N] [--jobs 2] [--seed N] [--out DIR] [--fledge PATH] [--release-every 4]
    combofuzz.py --show SEED    print the files of one program

Generics, closures, `??`, `?`, match, if let, operators, interfaces, value structs, json, reflect, and two modules
whose types, variants and functions have the same names (a.R and b.R), each inside an argument of another. run.py
compares values; this asks about the compiler:

- `fledge check` never panics, and never reports an internal error or an error in code the compiler made;
- what check accepts compiles in `fledge run`, `run --interpret` and `build --release`, and prints the same.

A function that check refuses is taken out and the rest is tried again. The messages of those refusals are counted in
OUT/refused.json: read them now and then, a refusal of a correct program is a fault too. Findings go to OUT/findings/.
"""
import argparse
import collections
import concurrent.futures
import json
import os
import random
import re
import shutil
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import clock  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
PRIM = ["int", "long", "f64", "bool", "str"]
NAMED = ["a.R", "b.R", "R", "a.K", "b.K", "K", "V", "Link"]

MODULE = """struct R {
	%(fields)s
}

enum K {
	%(variants)s
}

interface Named {
	fn name(s: Self) -> str
	fn size(s: Self) -> int {
		return 1
	}
}

impl Named for R {
	fn name(r: R) -> str {
		return "%(m)s-R"+str(r.x)
	}
}

impl Named for K {
	fn name(k: K) -> str {
		return match k {
			One => "%(m)s-One"
			Two(n) => "%(m)s-Two"+str(n)
			Deep(ks) => "%(m)s-Deep"+str(len(ks))
		}
	}
	fn size(k: K) -> int {
		return 2
	}
}

fn +(p: R, q: R) -> R {
	return made(p.x%(op)sq.x)
}

fn ==(p: R, q: R) -> bool {
	return p.x == q.x
}

fn <(p: R, q: R) -> bool {
	return p.x < q.x
}

fn [](r: R, i: int) -> int {
	return r.x+i
}

fn made(x: int) -> R {
	return R { %(init)sx: x }
}

fn tell[T: Named](n: T) -> str {
	return name(n)+str(size(n))
}

struct Box[T] {
	r: R
	v: T
}

fn box[T](v: T) -> Box[T] {
	return Box { r: made(3), v: v }
}

fn good[T](x: T) -> T! {
	return x
}

fn bad[T](x: T) -> T! {
	fail("%(m)s")
}

fn coded[T](x: T) -> T!K {
	fail(K.One)
}
"""
MODS = {
    "a": MODULE % dict(m="a", fields="x: int", variants="Two(int)\n\tOne\n\tDeep([K])", op="+", init=""),
    "b": MODULE % dict(m="b", fields="y: str\n\tx: int", variants="Deep([K])\n\tTwo(str)\n\tOne", op="-", init='y: "t", '),
}
HEAD = """use a
use b
use json
use reflect

struct R {
	x: int
	z: [int]
	o: a.R?
}

enum K {
	Pairs(a.R, b.R)
	Two(f64)
	One
}

value struct V {
	p: int
	q: f64
}

struct Pair[A, B] {
	a: A
	b: B
}

fn repeated[T](x: T) -> [T] {
	return [x, x]
}

fn same[T](x: T) -> T {
	return x
}

fn maybe[T](x: T, yes: bool) -> T? {
	if yes {
		return x
	}
	return none
}

fn first[T](xs: [T]) -> T? {
	if len(xs) == 0 {
		return none
	}
	return xs[0]
}

fn apply[A, B](x: A, f: fn(A) -> B) -> B {
	return f(x)
}

enum Link {
	Both(Link, Link)
	Tail(int?)
}

fn swap[A, B](p: Pair[A, B]) -> Pair[B, A] {
	return Pair { a: p.b, b: p.a }
}

interface Named {
	fn name(s: Self) -> str
	fn size(s: Self) -> int {
		return 3
	}
}

impl Named for R {
	fn name(r: R) -> str {
		return "R"+str(r.x)
	}
}

impl Named for K {
	fn name(k: K) -> str {
		return "K"
	}
}

fn tell[T: Named](n: T) -> str {
	return name(n)+str(size(n))
}

fn half(n: int) -> int requires n > -1000000 {
	return n/2
}
"""


def opt(t):
    return t + "?"


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.n = 0
        self.done = []  # (name, parameter types, result type) of the functions so far
        self.env = []
        self.tries = False  # may `?` be used here?

    def name(self):
        self.n += 1
        return f"v{self.n}"

    def type(self, d=2, wrap=True):
        r = self.r.random()
        if d == 0 or r < 0.3:
            return self.r.choice(PRIM)
        if r < 0.6:
            return self.r.choice(NAMED)
        if r < 0.72:
            return f"[{self.type(d-1)}]"
        if r < 0.8:
            return "{" + self.r.choice(["str", "int"]) + f": {self.type(d-1)}}}"
        if r < 0.88 and wrap:
            return opt(self.type(d - 1, False))
        if r < 0.94:
            return f"{self.r.choice('ab')}.Box[{self.type(d-1)}]"
        return f"Pair[{self.type(d-1)}, {self.type(d-1)}]"

    def parts(self, t):
        """('arr', x), ('map', k, v), ('opt', x), ('box', m, x), ('pair', a, b) or None."""
        if t.endswith("?"):
            return ("opt", t[:-1])
        if t[0] == "[":
            return ("arr", t[1:-1])
        if t[0] == "{":
            k, v = t[1:-1].split(": ", 1)
            return ("map", k, v)
        if t[1:6] == ".Box[":
            return ("box", t[0], t[6:-1])
        if t.startswith("Pair["):
            s, depth = t[5:-1], 0
            for i, c in enumerate(s):
                depth += (c in "[{") - (c in "]}")
                if c == "," and depth == 0:
                    return ("pair", s[:i], s[i + 2:])
        return None

    def ex(self, t, d):
        mine = [n for n, x in self.env if x == t]
        if mine and self.r.random() < 0.3:
            return self.r.choice(mine)
        if d <= 0 or self.r.random() < 0.15:
            return self.leaf(t, d)
        f = self.r.choice(self.forms(t))
        return f(t, d - 1)

    def leaf(self, t, d):
        r, p = self.r, self.parts(t)
        if p:
            k = p[0]
            if k == "opt":
                return f"maybe({self.ex(p[1], d-1)}, {r.choice(['true', 'false'])})"
            if k == "arr":
                return "[" + ", ".join(self.ex(p[1], d - 1) for _ in range(r.randint(1, 2))) + "]"
            if k == "map":
                key = '"k"' if p[1] == "str" else "1"
                return "{" + f"{key}: {self.ex(p[2], d-1)}" + "}"
            if k == "box":
                return f"{p[1]}.box[{p[2]}]({self.ex(p[2], d-1)})"
            how = f"Pair[{p[1]}, {p[2]}]" if r.random() < 0.8 else "Pair"
            return f"{how} {{ a: {self.ex(p[1], d-1)}, b: {self.ex(p[2], d-1)} }}"
        if t in ("a.R", "b.R"):
            return f"{t[0]}.made({self.ex('int', d-1)})"
        if t in ("a.K", "b.K"):
            x = self.ex("int" if t[0] == "a" else "str", d - 1)
            return r.choice([f"{t}.One", f"{t}.Two({x})", f"{t}.Deep([{t}.One{', ' + self.ex(t, d-1) if d > 0 else ''}])"])
        if t == "R":
            return f"R {{ x: {self.ex('int', d-1)}, z: {self.ex('[int]', d-1)}, o: {self.ex('a.R?', d-1)} }}"
        if t == "K":
            return r.choice(["K.One", f"K.Two({self.ex('f64', d-1)})", f"K.Pairs({self.ex('a.R', d-1)}, {self.ex('b.R', d-1)})"])
        if t == "Link":
            return f"Link.Both({self.ex(t, d-1)}, {self.ex(t, d-1)})" if d > 0 else f"Link.Tail({self.ex('int?', d-1)})"
        if t == "V":
            return f"V {{ p: {self.ex('int', d-1)}, q: {self.ex('f64', d-1)} }}"
        return {"int": str(r.randint(0, 9)), "long": f"long({r.randint(0, 9)})", "f64": f"{r.randint(0, 9)}.5",
                "bool": r.choice(["true", "false"]), "str": f'"{r.choice("xyz")}"'}[t]

    def res(self, t, d):
        """An expression of type T!: only where one can stand."""
        r = self.r
        fs = [f for f in self.done if f[2] == t]
        if fs and r.random() < 0.4:
            n, ps, _ = r.choice(fs)
            return f"{n}({', '.join(self.ex(p, d-1) for p in ps)})"
        k = r.random()
        if "Box[" in t or "Pair[" in t:
            k = 1  # json.read takes a generic struct only inside another type
        if k < 0.3:
            return f"json.read({t}, {'json.write' if r.random() < 0.8 else 'json.pretty'}({self.ex(t, d)}))"
        if k < 0.6:
            return f"reflect.decode({t}, reflect.encode({self.ex(t, d)}))"
        return f"{r.choice('ab')}.{r.choice(['good', 'bad', 'good'])}({self.ex(t, d)})"

    def fun(self, a, b, d):
        """A function value from a to b."""
        n = self.name()
        self.env.append((n, a))
        tries, self.tries = self.tries, False
        e = self.ex(b, d)
        self.tries = tries
        self.env.pop()
        return f"{n} => {e}"

    def forms(self, t):
        r, ex = self.r, self.ex
        p = self.parts(t)
        wrapped = bool(p) and p[0] == "opt"
        fs = [
            lambda t, d: f"same({ex(t, d)})",
            lambda t, d: f"same[{t}]({ex(t, d)})",
            lambda t, d: f"[{ex(t, d)}, {ex(t, d)}][{r.choice(['0', '1'])}]",
            lambda t, d: f"get({{\"k\": {ex(t, d)}}}, {ex('str', d)}, {ex(t, d)})",
            lambda t, d: self.through(t, d, "apply"),
            lambda t, d: self.through(t, d, "map"),
            lambda t, d: self.through(t, d, "pair"),
            lambda t, d: self.through(t, d, "swap"),
            lambda t, d: f"{r.choice('ab')}.box({ex(t, d)}).v",
            lambda t, d: self.leaf(t, d),
        ]
        if not wrapped:
            fs += [lambda t, d: f"({ex(opt(t), d)} ?? {ex(t, d)})"] * 2
            fs += [lambda t, d: f"({self.res(t, d)} ?? {ex(t, d)})"] * 3
            fs += [lambda t, d: f"({r.choice('ab')}.coded({ex(t, d)}) ?? {ex(t, d)})"]
            if self.tries:
                fs += [lambda t, d: f"{self.res(t, d)}?"] * 2
        else:
            fs += [lambda t, d: f"first({ex('[' + t[:-1] + ']', d)})", lambda t, d: f"maybe({ex(t[:-1], d)}, {ex('bool', d)})"]
        if p and p[0] == "arr":
            x = p[1]
            fs += [lambda t, d: f"map({ex(t, d)}, {self.fun(x, x, d)})", lambda t, d: f"filter({ex(t, d)}, {self.fun(x, 'bool', d)})",
                   lambda t, d: f"{ex(t, d)}[0..1]", lambda t, d: f"copy({ex(t, d)})", lambda t, d: f"array(2, {ex(x, d)})" if x in PRIM or x == "V" else f"repeated[{x}]({ex(x, d)})"]
        if t in ("a.R", "b.R"):
            fs += [lambda t, d: f"({ex(t, d)}+{ex(t, d)})"] * 2
        if t == "int":
            fs += [lambda t, d: f"{ex(r.choice(['a.R', 'b.R']), d)}.x", lambda t, d: f"{ex(r.choice(['a.R', 'b.R']), d)}[{ex('int', 0)}]",
                   lambda t, d: f"len({ex(r.choice(['str', '[b.K]', '{str: a.R}', '[V]']), d)})", lambda t, d: f"half({ex('int', d)})",
                   lambda t, d: f"({ex('int', d)}+{ex('int', d)})", lambda t, d: f"count([{ex('a.K', d)}], {self.fun('a.K', 'bool', d)})",
                   lambda t, d: f"{ex('V', d)}.p", lambda t, d: self.encoded(d)]
        if t == "bool":
            fs += [lambda t, d: self.compare(d), lambda t, d: f"({ex('bool', d)} && {ex('bool', d)})", lambda t, d: f"!{ex('bool', d)}",
                   lambda t, d: f"any([{ex('b.R', d)}], {self.fun('b.R', 'bool', d)})", lambda t, d: f"({ex('b.R?', d)} == none)"]
        if t == "str":
            fs += [lambda t, d: self.told(d), lambda t, d: self.told(d), lambda t, d: self.written(d), lambda t, d: self.written(d),
                   lambda t, d: f"str({ex(r.choice(['int', 'bool', 'long']), d)})", lambda t, d: f"({ex('str', d)}+{ex('str', d)})",
                   lambda t, d: f"$\"{{{ex('int', d)}}}\"", lambda t, d: f"join(map({ex('[a.R]', d)}, {self.fun('a.R', 'str', d)}), \",\")"]
        if t == "long":
            fs += [lambda t, d: f"sum([{ex('b.R', d)}], {self.fun('b.R', 'int', d)})", lambda t, d: f"reflect.id({r.choice(NAMED)})"]
        return fs

    def through(self, t, d, how):
        u = self.type(1)
        if how == "apply":
            return f"apply({self.ex(u, d)}, {self.fun(u, t, d)})"
        if how == "map":
            return f"map([{self.ex(u, d)}], {self.fun(u, t, d)})[0]"
        if how == "pair":
            return f"Pair {{ a: {self.ex(t, d)}, b: {self.ex(u, d)} }}.a"
        return f"swap(Pair {{ a: {self.ex(t, d)}, b: {self.ex(u, d)} }}).b"

    def encoded(self, d):
        return f"len(reflect.encode({self.ex(self.type(), d)}))"

    def written(self, d):
        return f"{self.r.choice(['json.write', 'json.pretty', 'json.write'])}({self.ex(self.type(), d)})"

    def told(self, d):
        m, k = self.r.choice(["a.", "b.", ""]), self.r.choice("RK")
        if self.r.random() < 0.4:
            # values of the interface: types side by side, chosen at run time
            xs = f"same[[{m}Named]]([{self.ex(m + 'R', d)}, {self.ex(m + 'K', d)}])"
            n = self.name()
            return self.r.choice([f"{m}name({xs}[{self.r.choice('01')}])", f"{m}tell({xs}[1])", f"join(map({xs}, {n} => {m}name({n})), \",\")"])
        return f"{m}{self.r.choice(['name', 'tell'])}({self.ex(m + k, d)})"

    def compare(self, d):
        t = self.r.choice(["int", "str", "a.R", "b.R", "f64"])
        return f"({self.ex(t, d)} {self.r.choice(['==', '<', '!=', '>='])} {self.ex(t, d)})"

    def stmts(self, d, ind):
        """Statements of one block; the names they add stay in self.env until the block ends."""
        r, out, pad = self.r, [], "\t" * ind
        for _ in range(r.randint(1, 3)):
            k, n = r.random(), self.name()
            t = self.type()
            if k < 0.45:
                e = self.ex(t, d)
                out.append(f"{pad}{r.choice(['let', 'let', 'var'])} {n}{': ' + t if r.random() < 0.7 else ''} = {e}")
                self.env.append((n, t))
            elif k < 0.62 and not t.endswith("?"):
                e = self.res(t, d) if r.random() < 0.6 else self.ex(opt(t), d)
                out.append(f"{pad}if let {n} = ({e}) {{")
                out += self.block(d - 1, ind + 1, [(n, t)])
                out.append(pad + "}")
            elif k < 0.85:
                m = r.choice("ab")
                x = self.name()
                arms = [("One", []), (f"Two({x})", [(x, "int" if m == "a" else "str")]), (f"Deep({x})", [(x, f"[{m}.K]")])]
                r.shuffle(arms)
                out.append(f"{pad}let {n}: {t} = match ({self.ex(m + '.K', d)}) {{")
                for a, new in arms:
                    self.env += new
                    out.append(f"{pad}\t{a} => {self.ex(t, d-1)}")
                    del self.env[len(self.env) - len(new):]
                out.append(pad + "}")
                self.env.append((n, t))
            else:
                out.append(f"{pad}for {n} in ({self.ex('[' + t + ']', d)}) {{")
                out += self.block(d - 1, ind + 1, [(n, t)])
                out.append(pad + "}")
        return out

    def block(self, d, ind, new):
        k, pad = len(self.env), "\t" * ind
        self.env += new
        out = self.stmts(max(d, 0), ind) if d > 0 and self.r.random() < 0.4 else []
        out.append(f"{pad}print(len({self.written(1)}))")
        del self.env[k:]
        return out

    def program(self):
        """The functions of the main file, each a list of lines, and main."""
        fns = []
        for k in range(self.r.randint(3, 7)):
            ps, t = [self.type() for _ in range(self.r.randint(0, 2))], self.type(wrap=False)
            names = [self.name() for _ in ps]
            self.env, self.tries = list(zip(names, ps)), True
            body = self.stmts(3, 1)
            body.append(f"\treturn {self.ex(t, 3)}")
            head = ", ".join(f"{n}: {p}" for n, p in zip(names, ps))
            fns.append((f"f{k}", [f"fn f{k}({head}) -> {t}! {{"] + body + ["}"]))
            self.env, self.tries = [], False
            args = ", ".join(self.ex(p, 1) for p in ps)
            fns.append((f"t{k}", [f"fn t{k}() {{", f"\tif let v = f{k}({args}) {{", "\t\tprint(json.write(v))", "\t} else e {", "\t\tprint(e)", "\t}", "}"]))
            self.done.append((f"f{k}", ps, t))
        return fns


def text(fns):
    """The main file, and for each of its lines the function it belongs to."""
    lines = HEAD.split("\n")
    owner = [None] * len(lines)
    for n, ls in fns:
        lines += [""] + ls
        owner += [None] + [n] * len(ls)
    have = {n for n, _ in fns}
    lines += ["", "fn main() {"] + [f"\t{n}()" for n in sorted(have) if n[0] == "t"] + ["}", ""]
    return "\n".join(lines), owner


ENV = {k: v for k, v in os.environ.items() if k not in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL", "ANTHROPIC_API_KEY", "OPENAI_API_KEY")}
ENV["FLEDGE_CACHE"] = "off"


def sh(cmd, cwd, timeout=60):
    code, out, err = clock.run(cmd, timeout=timeout, env=ENV, cwd=cwd)
    return code, out.decode("utf8", "replace"), err.decode("utf8", "replace")


def broken(code, out, err):
    """What is wrong with how the compiler itself ended, or None."""
    if "panicked at" in err:
        return "panic " + re.search(r"panicked at ([^\n]*)", err).group(1)
    if code == "timeout":
        return "timeout"
    if isinstance(code, int) and code < 0 or code in (134, 138, 139):
        return f"signal {code}"
    if "internal error" in out + err:
        return "internal error " + re.sub(r"\d+", "N", (out + err).split("internal error", 1)[1][:80])
    return None


def errors(out):
    try:
        return json.loads(out).get("errors", [])
    except (ValueError, AttributeError):
        return None


def trial(fl, d, fns, release):
    """(finding or None, functions left, refusals). `fns` is what the program has."""
    refused = []
    while True:
        src, owner = text(fns)
        open(os.path.join(d, "main.fdg"), "w").write(src)
        code, out, err = sh([fl, "check", "main.fdg"], d)
        b = broken(code, out, err)
        if b:
            return "check: " + b, fns, refused
        es = errors(out)
        if es is None:
            return "check: no JSON", fns, refused
        if not es:
            break
        bad = set()
        for e in es:
            m = re.sub(r"`[^`]*`|\d+", "_", e.get("message", ""))
            if e.get("file", "main.fdg") != "main.fdg":
                return f"check: error in {e['file'][:40]}: {e['code']} {m[:80]}", fns, refused
            line = int(re.match(r"\d+", e.get("at", "0")).group())
            refused.append((e["code"] + " " + m, e.get("source", "")))
            if 0 < line <= len(owner) and owner[line - 1]:
                bad.add(owner[line - 1])
        if not bad:
            return "check: error outside of the functions: " + refused[-1][0][:90], fns, refused
        fns = [f for f in fns if f[0] not in bad and not (f[0][0] == "t" and "f" + f[0][1:] in bad)]
        if not fns:
            return None, fns, refused
    want = None
    modes = [("run", [fl, "run", "main.fdg"]), ("interpret", [fl, "run", "--interpret", "main.fdg"])]
    if release:
        modes.append(("release", [fl, "build", "--release", "main.fdg", "-o", "prog"]))
    for m, cmd in modes:
        code, out, err = sh(cmd, d, 120)
        b = broken(code, out, err)
        if b:
            return f"{m}: {b}", fns, refused
        es = errors(out) if out.startswith('{"ok":false') else None
        if es:
            return f"{m}: refused after check: {es[0].get('code')} " + re.sub(r"`[^`]*`|\d+", "_", es[0].get("message", ""))[:90], fns, refused
        if m == "release":
            code, out, err = sh([os.path.join(d, "prog")], d)
        got = (code, out, re.sub(r"\S*prog\b", "", err))
        stop = re.search(r"FDG\d{4}", err)
        got = (code, out, stop and stop.group())
        want = want or got
        if got != want:
            # what each gave, and whether it does so again: a busy machine gives timeouts
            again = sh(cmd if m != "release" else [os.path.join(d, "prog")], d)
            with open(os.path.join(d, "outputs.txt"), "w") as f:
                f.write(f"run: {want!r}\n{m}: {got!r}\nits stderr: {err[-2000:]!r}\n{m} again: {again!r}\n")
            slow = "timeout" in (got[0], want[0])
            return f"{m}: " + ("timeout" if slow else "prints something else than run"), fns, refused
    return None, fns, refused


def one(a):
    fl, seed, release, keep = a
    d = tempfile.mkdtemp(prefix="combo")
    try:
        for m, s in MODS.items():
            open(os.path.join(d, m + ".fdg"), "w").write(s)
        fns = Gen(seed).program()
        total = len(fns)
        what, fns, refused = trial(fl, d, fns, release)
        if what:
            # the outputs of the first time: a rare fault may not come again
            first = os.path.join(d, "outputs.txt")
            first = open(first).read() if os.path.exists(first) else ""
            # take out what is not needed for it
            for f in list(fns):
                less = [g for g in fns if g is not f]
                if trial(fl, d, less, release)[0] == what:
                    fns = less
            trial(fl, d, fns, release)
            kind = re.sub(r"[^A-Za-z0-9]+", "-", what)[:70].strip("-")
            to = os.path.join(keep, f"{kind}-{seed}")
            os.makedirs(to, exist_ok=True)
            for f in ("a.fdg", "b.fdg", "main.fdg"):
                shutil.copy(os.path.join(d, f), to)
            open(os.path.join(to, "what.txt"), "w").write(what + "\n" + first)
        return seed, what, total, len(fns), refused
    finally:
        shutil.rmtree(d, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hours", type=float, default=0)
    ap.add_argument("--programs", type=int, default=0)
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--out", default=os.path.join(ROOT, "target", "combo"))
    ap.add_argument("--fledge", default=os.path.join(ROOT, "target", "release", "fledge"))
    ap.add_argument("--release-every", type=int, default=4)
    ap.add_argument("--show", type=int)
    a = ap.parse_args()
    if a.show is not None:
        print(text(Gen(a.show).program())[0])
        return 0
    keep = os.path.join(a.out, "findings")
    os.makedirs(keep, exist_ok=True)
    fl = os.path.abspath(a.fledge)
    if not a.hours and not a.programs:
        a.programs = 200
    clock.start()
    found, why, example = collections.Counter(), collections.Counter(), {}
    programs = made = left = 0
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        seed = a.seed
        while (a.hours and clock.active() < a.hours * 3600) or (a.programs and programs < a.programs):
            batch = [(fl, seed + i, (seed + i) % a.release_every == 0, keep) for i in range(a.jobs * 8)]
            seed += len(batch)
            for s, what, total, rest, refused in pool.map(one, batch):
                programs, made, left = programs + 1, made + total, left + rest
                if what:
                    found[what] += 1
                    if found[what] == 1:
                        print(f"seed {s}: {what}", flush=True)
                for m, src in refused:
                    why[m] += 1
                    example.setdefault(m, (s, src))
    json.dump([[n, m, *example[m]] for m, n in why.most_common()], open(os.path.join(a.out, "refused.json"), "w"), indent=1)
    print(json.dumps({"programs": programs, "functions": made, "accepted": left, "findings": sum(found.values()), "kinds": dict(found)}))
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
