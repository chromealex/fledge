#!/usr/bin/env python3
"""Fuzzing of FDG0030 (src/bounds.rs): an index that the compiler says is always out of range never gives a value.

Every index and slice of a random program goes through `got(ID, ...)`, which prints ID. The program runs with a
compiler that has no FDG0030, for many arguments: the ID of a reported place must never be printed. Arrays are
shared, changed by functions and function values, and numbers come from the arguments.
FDG2006 as well: a loop whose last round is said to go past the end must never be left after a round.
Usage: tools/indexfuzz.py --old FLEDGE_WITHOUT_FDG0030 [--fledge FLEDGE] [--seconds N] [--jobs N] [--seed N] [--out DIR]
"""
import argparse, json, os, random, re, subprocess, tempfile, time
from concurrent.futures import ThreadPoolExecutor

HEAD = """struct Box {
	xs: [int]
	n: int
}

enum E {
	None
	One([int])
	Two(int, int)
}

var all: [int] = []
var count = 0

fn got(id: int, v: int) -> int {
	print($"#{id}.")
	return v
}

fn add(xs: [int], x: int) -> int {
	push(xs, x)
	return len(xs)
}

fn drop(xs: [int]) -> int {
	if len(xs) > 0 {
		pop(xs)
	}
	return len(xs)
}

fn clear(b: Box) {
	b.xs = []
	b.n = 0
}

fn set(b: Box, n: int) {
	b.n = n
}

fn global(n: int) {
	push(all, n)
	count += 1
}

fn made(n: int) -> [int] {
	return array(n&3, n)
}

fn same(xs: [int]) -> [int] {
	return xs
}

fn call(f: fn(int) -> int, n: int) -> int {
	return f(n)
}

fn opt(n: int) -> int? {
	if n < 0 {
		return none
	}
	return n
}
"""

# `check` sees a program with one of these, or with an inline function, after other passes than one without
PAIR = """
value struct Pair {
	a: int
	b: int
}
"""
LOCK = """
fn locked(xs: [int], mu: mutex[int], x: int) {
	lock mu as s {
		push(xs, x)
	}
}

fn relocked(b: Box, mu: mutex[int], n: int) {
	lock mu as s {
		b.xs = array(n&3, n)
		b.n = n
	}
}
"""


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.n = self.ids = 0
        self.ints, self.longs, self.arrs, self.strs, self.boxes, self.fixed = [], [], [], [], [], set()
        self.pair, self.lock, self.inline, self.fns = self.r.random() < .5, self.r.random() < .4, self.r.random() < .5, []
        self.loopy = self.r.random() < .5
        self.budget = self.r.randint(3, 9) if self.loopy else self.r.randint(8, 34)

    def name(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def got(self, e):
        self.ids += 1
        return f"got({self.ids}, {e})"

    def const(self):
        r = self.r
        return str(r.choice([0, 0, 1, 1, 2, 2, 3, 3, 4, 5, -1, -1, -2, 7]) if r.random() < .96 else r.choice([2147483647, -2147483647, 1073741824, 65536]))

    def arr(self):
        r = self.r
        x = r.random()
        if x < .62 and self.arrs: return r.choice(self.arrs)
        if x < .8 and self.boxes: return r.choice(self.boxes) + ".xs"
        if x < .86: return "all"
        if x < .9 and self.arrs: return f"same({r.choice(self.arrs)})"
        return r.choice(self.arrs) if self.arrs else "all"

    def int(self, d=2):
        r = self.r
        x = r.random()
        if d <= 0 or x < .34:
            if self.ints and r.random() < .66: return r.choice(self.ints)
            return self.const()
        if x < .5: return f"len({self.arr()})"
        if x < .55 and self.strs: return f"len({r.choice(self.strs)})"
        if x < .60 and self.boxes: return r.choice(self.boxes) + ".n"
        if x < .86:
            op = r.choice(["+", "-", "+", "-", "+", "-", "*", "/", "%", "&", ">>", "|", "<<"])
            return f"({self.int(d-1)}{op}{self.int(d-1) if op not in ('>>', '<<') else r.randint(0, 3)})"
        if x < .9: return f"{r.choice(['min', 'max'])}({self.int(d-1)}, {self.int(d-1)})"
        if x < .915: return f"abs({self.int(d-1)})"
        if x < .925: return f"(-{self.int(0)})".replace("--", "")
        if x < .935: return f"(~{self.int(0)})"
        if x < .95: return f"add({self.arr()}, {self.int(0)})"
        if x < .96: return f"drop({self.arr()})"
        if x < .97: return f"(opt({self.int(d-1)}) ?? {self.int(0)})"
        if x < .98: return f"find({self.arr()}, {self.int(0)})"
        if x < .985: return "count"
        return self.index(d-1)

    def long(self):
        r = self.r
        if self.longs and r.random() < .6:
            a = r.choice(self.longs)
            return a if r.random() < .5 else f"({a}{r.choice('+-*')}{r.choice([self.int(0), '9223372036854775807', '4611686018427387904', '2'])})"
        return f"long({self.int(1)})"

    def index(self, d=2):
        r = self.r
        x = r.random()
        if x < .72:
            a = self.arr()
            i = r.choice([self.const(), self.int(d), self.int(1), f"len({a})", f"(len({a})-{r.randint(0, 3)})", f"(len({a})+{self.int(0)})"])
            return self.got(f"{a}[{i}]")
        if x < .78: return self.got(f"{self.arr()}[{self.long()}]")
        if x < .84 and self.strs: return self.got(f"{r.choice(self.strs)}[{self.int(1)}]")
        if x < .88: return self.got(f"[{', '.join(self.const() for _ in range(r.randint(1, 3)))}][{self.int(1)}]")
        b = r.choice(["", self.int(1), self.int(1)])
        a = r.choice(["", self.int(1), self.int(0)])
        if not a and not b: a = "1"
        src = r.choice(self.strs) if self.strs and r.random() < .4 else self.arr()
        return self.got(f"len({src}[{a}..{b}])")

    def guarded(self, t, loop):
        """An index behind a check that is often right, and sometimes wrong by one or the wrong way round."""
        r = self.r
        a = r.choice(self.strs) if self.strs and r.random() < .15 else self.arr()
        if "(" in a: a = "all"
        op = lambda good: good if r.random() < .85 else r.choice(["<", "<=", ">", ">=", "==", "!="])
        x = r.random()
        if x < .4:
            i = r.choice([self.int(0), self.int(1)])
            c = [f"{i} {op('>=')} 0", f"{i} {op('<')} len({a})"]
            if r.random() < .5: c.reverse()
            c = " && ".join(c[:r.choice([1, 2, 2, 2])])
        elif x < .7:
            k = r.randint(0, 3); i = str(k if r.random() < .8 else k+1)
            c = f"len({a}) {op('>')} {k}" if r.random() < .6 else f"{k} {op('<')} len({a})"
        else:
            k = r.randint(0, 4); i = str(max(0, k-r.randint(0, 2))) if r.random() < .7 else f"(len({a})-{r.randint(0, 2)})"
            c = f"len({a}) {op('==')} {k}"
        e = self.got(f"{a}[{i}]") if r.random() < .85 else self.got(f"len({a}[{r.choice(['0', '', i])}..{i}])")
        mid = [f"{t}\t{r.choice([f'push({self.arr()}, 1)', f'drop({self.arr()})', f'add({self.arr()}, 2)', 'global(3)', 'clear(box)', 'set(box, 2)'])}"] if r.random() < .25 else []
        y = r.random()
        if y < .55: return [f"{t}if {c} {{"] + mid + [f"{t}\tprint({e})", t + "}"]
        if y < .75: return [f"{t}if !({c}) {{", f"{t}\t{r.choice(['break', 'continue', 'return']) if loop else 'return'}", t + "}"] + [m[1:] for m in mid] + [f"{t}print({e})"]
        if y < .9: return [f"{t}if {c} && {e} > 0 {{", f"{t}\tcount += 1", t + "}"]
        return [f"{t}if !({c}) || {e} > 0 {{", f"{t}\tcount += 1", t + "}"]

    def cond(self, d=2):
        r = self.r
        x = r.random()
        if d > 0 and x < .24: return f"({self.cond(d-1)} {r.choice(['&&', '||'])} {self.cond(d-1)})"
        if d > 0 and x < .29: return f"!({self.cond(d-1)})"
        op = r.choice(["<", "<=", ">", ">=", "==", "!="])
        if x < .62: return f"len({self.arr()}) {op} {r.choice([self.const(), self.int(1)])}"
        if x < .68 and self.longs: return f"{self.long()} {op} {self.long()}"
        if x < .71: return f"opt({self.int(1)}) {r.choice(['==', '!='])} none"
        return f"{self.int(1)} {op} {self.int(1)}"

    def block(self, ind, depth, loop):
        keep = [list(x) for x in (self.ints, self.longs, self.arrs, self.strs, self.boxes, self.fns)]
        out = []
        for _ in range(self.r.randint(1, 4)):
            if self.budget <= 0: break
            out += self.stmt(ind, depth, loop)
            if out and out[-1].strip().startswith(("return", "break", "continue")): break
        self.ints, self.longs, self.arrs, self.strs, self.boxes, self.fns = keep
        return out or ["\t"*ind + "count += 1"]

    def stmt(self, ind, depth, loop):
        r = self.r
        self.budget -= 1
        t = "\t"*ind
        x = r.random()
        if self.loopy and depth > 0 and r.random() < .5: x = .86
        if self.lock and r.random() < .08:
            return [t + r.choice([f"locked({self.arr()}, mu, {self.int(0)})", f"relocked({r.choice(self.boxes)}, mu, {self.int(0)})" if self.boxes else "locked(all, mu, 1)",
                                  f"lock mu as s {{\n{t}\tpush({self.arr()}, {self.int(0)})\n{t}}}"])]
        if self.inline and r.random() < .1:
            if self.fns and r.random() < .6: return [f"{t}count += {r.choice(self.fns)}({self.const()})"]
            # made here, called later, when the array may be another length
            a = r.choice([a for a in self.arrs if a in self.fixed] or ["all"]); f = self.name("f")
            e = r.choice([f"add({a}, q)", f"drop({a})", self.got(f"{a}[{r.choice([self.const(), 'q', f'len({a})-1', f'len({a})'])}]")])
            self.fns.append(f)
            return [f"{t}let {f}: fn(int) -> int = q => {e}"]
        if x < .04: return [f"{t}print({self.index()})"]
        if x < .24: return self.guarded(t, loop)
        if x < .27:
            e = self.int(); n = self.name("i"); self.ints.append(n)
            return [f"{t}var {n} = {e}"]
        if x < .30:
            e = self.long(); n = self.name("w"); self.longs.append(n)
            return [f"{t}var {n}: long = {e}"]
        if x < .40:
            e = r.choice(["[]", "[]", f"[{self.int(0)}]", f"[{self.int(0)}, {self.int(0)}, 3]", self.arr(), self.arr(), f"made({self.int(1)})", f"array({self.int(1)}&7, {self.int(0)})",
                          f"copy({self.arr()})", f"map({self.arr()}, x => x+{self.int(0)})", f"filter({self.arr()}, x => x > {self.int(0)})"])
            if r.random() < .1: e = self.arr() + "[1..]"
            n = self.name("a"); self.arrs.append(n)
            return [f"{t}var {n}: [int] = {e}"]
        if x < .43:
            e = r.choice(['"abc"', '""', f'str({self.int(1)})', f'split("a,b,cc", ",")[{r.randint(0, 2)}]'])
            n = self.name("s"); self.strs.append(n)
            return [f"{t}let {n} = {e}"]
        if x < .47:
            a, i = self.arr(), self.int(1); n = self.name("b"); self.boxes.append(n)
            return [f"{t}let {n} = Box {{ xs: {a}, n: {i} }}"]
        if x < .53 and self.ints:
            v = [i for i in self.ints if i not in self.fixed]
            if v: return [f"{t}{r.choice(v)} {r.choice(['=', '+=', '-=', '*='])} {self.int(1)}"]
        if x < .55 and self.longs: return [f"{t}{r.choice(self.longs)} {r.choice(['=', '+=', '-=', '*='])} {self.long()}"]
        if x < .58 and self.arrs:
            return [f"{t}{r.choice([a for a in self.arrs])} = {r.choice(['[]', '[1, 2]', self.arr(), f'made({self.int(0)})'])}"] if not set(self.arrs) & self.fixed else [f"{t}count += 1"]
        if x < .68:
            a = self.arr()
            return [t + r.choice([f"push({a}, {self.int(1)})", f"push({a}, {self.int(1)})", f"add({a}, {self.int(0)})", f"drop({a})", f"insert({a}, 0, {self.int(0)})",
                                  f"if len({a}) > 0 {{ remove({a}, 0) }}", f"sort({a})", f"global({self.int(0)})", f"count += call(x => add({a}, x), {self.int(0)})" if self.inline else f"push({a}, 3)", f"reverse({a})"])]
        if x < .70 and self.boxes:
            b = r.choice(self.boxes)
            return [t + r.choice([f"clear({b})", f"set({b}, {self.int(1)})", f"{b}.n = {self.int(1)}", f"{b}.n += 1", f"{b}.xs = {self.arr()}", f"push({b}.xs, 1)"])]
        if x < .715 and self.pair:
            n = self.name("p"); e, f = self.int(1), self.int(1)
            out = [f"{t}var {n} = Pair {{ a: {e}, b: {f} }}"]
            if r.random() < .5: m = self.name("p"); out += [f"{t}var {m} = {n}", f"{t}{m}.a = {self.int(0)}"]
            return out + [f"{t}print({self.got(f'{self.arr()}[{n}.{r.choice(chr(97)+chr(98))}]')})"]
        if depth <= 0 or x > .985:
            if loop and r.random() < .5: return [t + r.choice(["break", "continue"])]
            return [f"{t}count += 1"] if r.random() < .6 or ind == 1 else [f"{t}return"]
        if x < .85:
            c = self.cond()
            out = [f"{t}if {c} {{"] + self.block(ind+1, depth-1, loop)
            y = r.random()
            if y < .2 and out[-1].strip() not in ("break", "continue", "return"): out += [t + "\t" + (r.choice(["break", "continue", "return"]) if loop else "return")]
            if y > .6: out += [f"{t}}} else {{"] + self.block(ind+1, depth-1, loop)
            return out + [t + "}"]
        if x < .865:
            # over the length of an array, often one too far: a mark in each round, and one after the loop
            a = self.arr() if r.random() < .8 or not self.strs else r.choice(self.strs)
            if "(" in a: a = "all"
            i = self.name("k"); self.ids += 1; mark = self.ids
            at = r.choice([i, f"{i}+1", f"{i}+1", f"{i}-1", f"{i}+2"])
            e = r.choice([self.got(f"{a}[{at}]"), self.got(f"{a}[{at}]"), self.got(f"len({a}[{i}..{i}+{r.randint(1, 2)}])")])
            use = f"{t}\tprint({e})"
            if r.random() < .3: use = f"{t}\tif {at} {r.choice(['<', '<='])} len({a}) && {e} > 0 {{\n{t}\t\tcount += 1\n{t}\t}}"
            self.ints.append(i); self.fixed.add(i)
            more = self.block(ind+1, depth-1, True) if r.random() < .5 else []
            self.ints.remove(i)
            if more and more[-1].strip() in ("break", "continue", "return"): body = [use] + more
            else: body = more + [use] if r.random() < .6 else [use] + more
            hi = f"len({a})" + r.choice(["", "", "", "+1", "-1", "-2"])
            return [f"{t}for {i} in {r.choice(['0', '0', '0', '1', self.int(0)])}..{hi} {{", f'{t}\tprint("@in{mark}.")'] + body + [t + "}", f'{t}print("@out{mark}.")']
        if x < .89:
            a, b = self.int(1), self.int(1)
            i = self.name("k"); self.ints.append(i); self.fixed.add(i)
            out = [f"{t}for {i} in {a}..min({b}, 6) {{", f"{t}\tlimit()"] + self.block(ind+1, depth-1, True) + [t + "}"]
            self.ints.remove(i)
            return out
        if x < .92:
            a = self.arr(); i = self.name("k"); self.ints.append(i); self.fixed.add(i)
            out = [f"{t}for {i} in {a} {{", f"{t}\tlimit()"] + self.block(ind+1, depth-1, True) + [t + "}"]
            self.ints.remove(i)
            return out
        if x < .95:
            c = self.cond(1)
            step = []
            v = [i for i in self.ints if i not in self.fixed]
            if v and r.random() < .7:
                i = r.choice(v); up = r.random() < .6
                c = f"{i} {r.choice(['<', '<=', '!=']) if up else r.choice(['>', '>='])} {self.int(1)}" + (f" && {c}" if r.random() < .3 else "")
                step = [f"{t}\t{i} {'+=' if up else '-='} {r.randint(1, 2)}"]
            body = self.block(ind+1, depth-1, True)
            return [f"{t}while {c} {{", f"{t}\tlimit()"] + (step + body if r.random() < .5 else [b for b in body if b.strip() not in ("break", "continue", "return") or b.startswith(t + "\t\t")] + step) + [t + "}"]
        if x < .97:
            v = self.int(1); a, b = self.block(ind+1, depth-1, loop), self.block(ind+1, depth-1, loop)
            return [f"{t}match {v} {{", f"{t}\t{r.randint(0, 1)} => {{"] + ["\t" + s for s in a] + [f"{t}\t}}", f"{t}\t_ => {{"] + ["\t" + s for s in b] + [f"{t}\t}}", t + "}"]
        e = self.name("e"); y, i, j = self.name("y"), self.name("y"), self.name("y")
        val = r.choice([f"E.One({self.arr()})", f"E.Two({self.int(1)}, {self.int(1)})", "E.None"])
        self.arrs.append(y); self.fixed.add(y); a = self.block(ind+1, depth-1, loop); self.arrs.remove(y); self.fixed.discard(y)
        self.ints += [i, j]; self.fixed |= {i, j}; b = self.block(ind+1, depth-1, loop); self.ints = self.ints[:-2]
        return [f"{t}let {e} = {val}", f"{t}match {e} {{", f"{t}\tE.One({y}) => {{"] + ["\t" + s for s in a] + [f"{t}\t}}", f"{t}\tE.Two({i}, {j}) => {{"] + ["\t" + s for s in b] + [f"{t}\t}}", f"{t}\tE.None => count += 1", t + "}"]

    def program(self):
        self.ints, self.arrs, self.boxes, self.strs = ["n", "m"], ["xs", "ys"], ["box"], ["text"]
        self.fixed = {"n", "m", "xs", "ys"}
        body = []
        while self.budget > 0: 
            s = self.stmt(1, 3, False)
            body += s
        calls = ["work(n, m, xs, ys, box, text)", "work(m, n, xs, xs, Box { xs: ys, n: m }, \"\")", "work(len(xs), 2, ys, box.xs, box, \"abc\")"]
        main = """
var rounds = 0

fn limit() {
	rounds += 1
	if rounds > 400 {
		exit(0)
	}
}

fn main() {
	let n = int(args()[0])
	let m = int(args()[1])
	let xs = array(int(args()[2]), n)
	let ys = array(int(args()[3]), m)
	let box = Box { xs: array(int(args()[4]), 1), n: m }
	let text = args()[5]
	""" + "\n\t".join(calls[:self.r.randint(1, 3)]) + "\n}\n"
        src = HEAD + (PAIR if self.pair else "") + (LOCK if self.lock else "") + main + "\nfn work(n: int, m: int, xs: [int], ys: [int], box: Box, text: str) {\n" + "\n".join(body) + "\n}\n"
        if self.lock:
            src = src.replace("text: str) {", "text: str, mu: mutex[int]) {").replace("\tlet n = int(args()[0])", "\tlet mu = mutex(0)\n\tlet n = int(args()[0])")
            src = re.sub(r"(?m)^(\twork\(.*)\)$", r"\1, mu)", src)
        return src


def call(*cmd):
    try:
        p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30)
        return p.returncode, p.stdout.decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        return -99, "timeout"


def one(seed, o):
    g = Gen(seed)
    src = g.program()
    f = os.path.join(o.out, f"i{seed}.fdg")
    open(f, "w").write(src)
    res = dict(programs=1, invalid=0, places=g.ids, reported=0, late=0, late_seen=0, never=0, bad=0)
    keep = False
    code, out = call(o.fledge, "check", f)
    errs, late = [], []
    if code == 0:
        late = [w for w in json.loads(out.splitlines()[0]).get("warnings", []) if w["code"] == "FDG2006"]
    if code == 1:
        try: errs = json.loads(out.splitlines()[0])["errors"]
        except Exception: errs = [dict(code="?", message=out[:300], at="0")]
    if code not in (0, 1) or any(e["code"] not in ("FDG0030", "FDG0024") for e in errs):
        crash = code not in (0, 1)
        res["bad" if crash else "invalid"] = 1
        if crash: print(f"BAD seed {seed}: check ended with {code}: {out[:300]}", flush=True)
        if o.show and not crash: print(f"invalid {f}: {out[:400]}", flush=True)
        if not crash and not o.show: os.remove(f)
        return res
    r, seen = random.Random(seed), set()
    done, ran = set(), set()
    for k in range(o.runs):
        a = [str(r.choice([0, 1, 2, 3, 4, -1, -3, 7, 2147483647 if k % 5 == 4 else 5])) for _ in range(2)] + [str(r.choice([0, 1, 2, 3, 4, 6])) for _ in range(3)] + [r.choice(["", "a", "abc", "abcdef"])]
        c, text = call(o.old, "run", "--interpret", f, *a)
        seen |= {int(x) for x in re.findall(r"#(\d+)\.", text)}
        last = {}
        for what, x in re.findall(r"@(in|out)(\d+)\.", text):
            if what == "out" and last.get(x) == "in": done.add(x)
            if what == "in": ran.add(x)
            last[x] = what
        if c == -99: res["slow"] = 1; continue  # its loops grow what they go over
        if c not in (0, 101): keep = True; res["bad"] = 1; print(f"BAD seed {seed}: run {a} ended with {c}: {text[-300:]}", flush=True)
    res["never"] = g.ids - len(seen)
    lines = src.split("\n")
    for e in errs:
        if e["code"] != "FDG0030": continue
        res["reported"] += 1
        # the place is the index itself: the last `got(ID, ` before it
        m = re.match(r"(\d+):(\d+)", e["at"])
        before = lines[int(m[1])-1].encode()[:int(m[2])-1].decode()
        ids = re.findall(r"got\((\d+), (?:len\()?$", before)
        if not ids: res["other"] = 1; continue
        if int(ids[-1]) in seen:
            keep = True; res["bad"] = 1
            print(f"BAD seed {seed}: {f}: #{ids[-1]} gave a value: {json.dumps(e)}", flush=True)
    for w in late:
        res["late"] += 1
        m = re.search(r'"@in(\d+)\.', src.split("\n")[int(re.search(r"\(line (\d+)\)", w["message"])[1])])
        if not m: res["other"] = res.get("other", 0) + 1; continue
        res["late_seen"] += m[1] in ran
        if m[1] in done:
            keep = True; res["bad"] = 1
            print(f"BAD seed {seed}: {f}: loop {m[1]} ended after a round: {json.dumps(w)}", flush=True)
    if not keep: os.remove(f)
    return res


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--old", required=True); p.add_argument("--fledge", default="target/release/fledge")
    p.add_argument("--seconds", type=float, default=60); p.add_argument("--jobs", type=int, default=4)
    p.add_argument("--seed", type=int, default=1); p.add_argument("--out", default=None); p.add_argument("--runs", type=int, default=12)
    p.add_argument("--show", action="store_true", help="print programs that do not compile")
    o = p.parse_args()
    o.out = o.out or tempfile.mkdtemp(); os.makedirs(o.out, exist_ok=True)
    total, seed, end = {}, o.seed, time.time() + o.seconds
    with ThreadPoolExecutor(o.jobs) as pool:
        while time.time() < end:
            for res in pool.map(lambda s: one(s, o), range(seed, seed+200)):
                for k, v in res.items(): total[k] = total.get(k, 0) + v
            seed += 200
    print(json.dumps(total))


if __name__ == "__main__": main()
