#!/usr/bin/env python3
"""Fuzzing of FDG0024 (src/refute.rs): a contract that the compiler says always fails must fail in every run.

Random programs take what is unknown from the number of arguments. When `fledge check` reports FDG0024, the same
program runs with a compiler that has no FDG0024, whatever the arguments it must stop with a runtime error, and when
it gets to the reported statement, there and with the same values. Printed at the end: programs, reports, programs
that always break a contract, reports whose clause was seen to fail (the others stop with another error before).
Usage: tools/contractfuzz.py --old FLEDGE_WITHOUT_FDG0024 [--fledge FLEDGE] [--seconds N] [--jobs N] [--seed N] [--out DIR]
"""
import argparse, json, os, random, re, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

HEAD = """struct R {
	lo: int
	hi: int
	invariant lo <= hi+3
}

struct N {
	r: R
	xs: [int]
}

enum E {
	A
	B(int)
	C(int, int)
}

var total = 0

fn need(n: int) -> int requires n >= 0 {
	return n+1
}

fn below(n: int, m: int) -> int requires n < m ensures result <= m {
	return n+1
}

fn first(xs: [int]) -> int requires len(xs) > 0 {
	return xs[0]
}

fn wide(n: long) -> long requires n > -5 && n < 4000000000 {
	return n*3
}

fn real(x: f64) -> f64 requires x >= 0.5 {
	return x-1.0
}

fn named(s: str) -> str requires starts_with(s, "a") || len(s) > 2 {
	return s + "b"
}

fn keep(x: int) -> int ensures result > -6 {
	return x
}

fn add(xs: [int], x: int) ensures len(xs) == old(len(xs))+1 {
	push(xs, x)
}

fn take(xs: [int]) {
	if len(xs) > 1 {
		pop(xs)
	}
}

fn move(r: R, n: int) -> R requires n != 3 {
	r.lo += n
	return r
}

fn pass(r: R) -> R {
	return r
}

fn of(e: E) -> int {
	match e {
		E.A => return 1
		E.B(n) => return need(n)
		E.C(a, b) => {
			return below(a, b)
		}
	}
}

fn opt(n: int) -> int? {
	if n < 0 {
		return none
	}
	return n
}

fn deep(n: int) -> int requires n < 9 {
	if n <= 0 {
		return 0
	}
	return deep(n-2)+1
}

fn early(n: int) -> int {
	if n > 2 {
		return need(n)
	}
	total += n
	return n-2
}

"""

class G:
    def __init__(s, r): s.r, s.out, s.n, s.ints, s.arrs, s.recs, s.ro = r, [], 0, [], [], [], []
    def name(s, p): s.n += 1; return f"{p}{s.n}"
    def lit(s): return str(s.r.choice([0, 1, 2, 3, -1, -2, 5, 7, -4, 10, s.r.randint(-20, 20)]))
    def int(s, d=2):
        r = s.r.random()
        if d == 0 or r < .3: return s.r.choice(s.ints + s.ro) if (s.ints or s.ro) and s.r.random() < .7 else s.lit()
        a, b = s.int(d-1), s.int(d-1)
        k = s.r.randrange(17)
        if k < 5: return f"({a}{s.r.choice('+-*')}{b})"
        if k == 5: return f"({a}{s.r.choice('/%')}{s.r.choice(['2', '3', '-3', b])})"
        if k == 6: return f"{s.r.choice(['min', 'max'])}({a}, {b})"
        if k == 7: return f"abs({a})"
        if k == 8 and s.arrs: return f"len({s.r.choice(s.arrs)})"
        if k == 9 and s.arrs: return f"{s.r.choice(s.arrs)}[0]"
        if k == 10 and s.recs: return f"{s.r.choice(s.recs)}.{s.r.choice(['lo', 'hi'])}"
        if k == 11: return s.r.choice(["len(args())", "total", "(1-len(args()))"])
        if k == 12: return f"({a}{s.r.choice(['&', '|', '^', '<<', '>>'])}{s.r.choice(['1', '3', b])})"
        if k == 13: return f"-({a})"
        if k == 14 and s.arrs and s.r.random() < .5: return f"pop({s.r.choice(s.arrs)})"
        return s.call(d-1)
    def call(s, d):
        k = s.r.randrange(10)
        a = s.int(d)
        if k == 0 and s.arrs: return f"first({s.r.choice(s.arrs)})"
        if k == 1: return f"below({a}, {s.int(d)})"
        if k == 2: return f"keep({a})"
        if k == 3: return f"of({s.enum(d)})"
        if k == 4: return f"deep({a})"
        if k == 5: return f"early({a})"
        if k == 6 and s.recs: return f"move({s.r.choice(s.recs)}, {a}).hi"
        if k == 7: return f"(opt({a}) ?? {s.int(d)})"
        return f"need({a})"
    def enum(s, d): return s.r.choice(["E.A", f"E.B({s.int(d)})", f"E.C({s.int(d)}, {s.int(d)})"])
    def cond(s, d=1):
        k = s.r.randrange(8)
        if k < 5: return f"{s.int(d)} {s.r.choice(['<', '<=', '>', '>=', '==', '!='])} {s.int(d)}"
        if k == 5: return f"len(args()) {s.r.choice(['>', '<', '=='])} {s.r.randrange(3)}"
        if k == 6: return f"({s.cond(d)}) && ({s.cond(d)})"
        return f"!({s.cond(d)}) || {s.cond(d)}"
    def line(s, t, x): s.out.append("\t"*t + x)
    def block(s, t, n, loop=False):
        save = len(s.ints), len(s.arrs), len(s.recs), len(s.ro)
        for _ in range(n): s.stmt(t, loop)
        for l, k in zip((s.ints, s.arrs, s.recs, s.ro), save): del l[k:]
    def stmt(s, t, loop):
        k = s.r.randrange(24)
        if k < 4: x = s.name("n"); s.line(t, f"var {x} = {s.int()}"); s.ints.append(x)
        elif k == 4: x = s.name("a"); s.line(t, f"let {x}: [int] = [{', '.join(s.int(1) for _ in range(s.r.randrange(3)))}]"); s.arrs.append(x)
        elif k == 5 and s.arrs: x = s.name("a"); s.line(t, f"let {x} = {s.r.choice(s.arrs)}"); s.arrs.append(x)
        elif k == 6: x = s.name("r"); s.line(t, f"let {x} = R {{ lo: {s.int(1)}, hi: {s.int(1)} }}"); s.recs.append(x)
        elif k == 7 and s.recs: x = s.name("r"); s.line(t, f"let {x} = {s.r.choice(['', 'pass'])}({s.r.choice(s.recs)})"); s.recs.append(x)
        elif k == 8 and s.ints: s.line(t, f"{s.r.choice(s.ints)} {s.r.choice(['=', '+=', '-=', '*='])} {s.int(1)}")
        elif k == 9 and s.recs: s.line(t, f"{s.r.choice(s.recs)}.{s.r.choice(['lo', 'hi'])} {s.r.choice(['=', '+=', '-='])} {s.int(1)}")
        elif k == 10 and s.arrs: s.line(t, s.r.choice(["push({a}, {i})", "add({a}, {i})", "take({a})", "{a}[0] = {i}"]).format(a=s.r.choice(s.arrs), i=s.int(1)))
        elif k == 11 and s.arrs and s.recs:
            b, a = s.name("b"), s.name("a")
            s.line(t, f"let {b} = N {{ r: {s.r.choice(s.recs)}, xs: {s.r.choice(s.arrs)} }}")
            s.line(t, f"let {a} = {b}.xs"); s.arrs.append(a)
            s.line(t, f"{b}.r.lo -= {s.int(0)}")
        elif k == 12 and s.arrs:
            b, a = s.name("b"), s.name("a"); s.line(t, f"let {b} = [{s.r.choice(s.arrs)}]"); s.line(t, f"let {a} = {b}[0]"); s.arrs.append(a)
        elif k in (13, 14) and t < 4:
            s.line(t, f"if {s.cond()} {{"); s.block(t+1, s.r.randint(1, 3), loop)
            if s.r.random() < .4: s.line(t, "} else {"); s.block(t+1, s.r.randint(1, 2), loop)
            s.line(t, "}")
        elif k == 15 and t < 4:
            i = s.name("i"); s.line(t, f"for {i} in {s.int(1)}..{s.r.choice(['3', '2', '5', 'len(args())', s.lit()])} {{"); s.ro.append(i); s.block(t+1, s.r.randint(1, 3), True); s.line(t, "}")
            if i in s.ro: s.ro.remove(i)
        elif k == 16 and t < 3:
            i = s.name("w"); s.line(t, f"var {i} = {s.lit()}"); s.line(t, f"while {i} > 0 {{"); s.line(t+1, f"{i} -= {s.r.randint(1, 3)}"); s.ro.append(i); s.block(t+1, s.r.randint(1, 2), True); s.line(t, "}")
            if i not in s.ro: s.ro.append(i)
        elif k == 17 and t < 4 and s.arrs:
            i = s.name("x"); s.line(t, f"for {i} in copy({s.r.choice(s.arrs)}) {{"); s.ro.append(i); s.block(t+1, s.r.randint(1, 2), True); s.line(t, "}")
            if i in s.ro: s.ro.remove(i)
        elif k == 18 and loop and t > 1: s.line(t, f"if {s.cond(0)} {{"); s.line(t+1, s.r.choice(["break", "continue"])); s.line(t, "}")
        elif k == 19 and s.r.random() < .4: s.line(t, f"if {s.cond(0)} {{"); s.line(t+1, s.r.choice(["return", "exit(0)"])); s.line(t, "}")
        elif k == 20: s.line(t, s.r.choice([f"print(wide(long({s.int(1)})*{s.lit()}))", f"print(real(f64({s.int(1)})/2.0))", f"print(named(str({s.int(1)})))", f"print(named(\"{s.r.choice(['a', 'b', 'abc', 'xy'])}\"))"]))
        elif k == 21 and t < 4:
            v = s.name("v"); s.line(t, f"match {s.enum(1)} {{"); s.line(t+1, f"E.B({v}) => print(need({v}))"); s.line(t+1, f"_ => total += {s.int(1)}"); s.line(t, "}")
        else: s.line(t, f"print({s.call(1)})")

def program(seed):
    g = G(random.Random(seed)); g.block(1, g.r.randint(2, 9))
    return HEAD + "fn main() {\n" + "\n".join(g.out) + "\n}\n"

def main():
    ap = argparse.ArgumentParser(); here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    ap.add_argument("--old", required=True); ap.add_argument("--fledge", default=here + "/target/release/fledge")
    ap.add_argument("--seconds", type=float, default=60); ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--seed", type=int, default=1); ap.add_argument("--out", default="contractfuzz-out")
    o = ap.parse_args(); os.makedirs(o.out, exist_ok=True)
    env = {k: v for k, v in os.environ.items() if k not in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL")}
    count = dict(programs=0, invalid=0, reported=0, always_fails=0, seen=0, earlier=0, bad=0)
    def call(*a):
        try: r = subprocess.run(a, capture_output=True, text=True, env=env, timeout=20, errors="replace"); return r.returncode, r.stdout + r.stderr
        except subprocess.TimeoutExpired: return "timeout", ""
    def one(seed):
        src = program(seed); f = f"{o.out}/p{seed}.fdg"; open(f, "w").write(src)
        c, out = call(o.fledge, "check", f)
        res = {"programs": 1}; keep = False
        said = re.search(r'"FDG0024","message":"((?:[^"\\]|\\.)*)"', out)
        if c != 0 and not said: res["invalid"] = 1; keep = c not in (0, 1) or "FDG" not in out
        else:
            g, line = f, 0
            if said:
                # a marker before the statement that is reported, to tell a stop before it from one behind it
                line = int(re.search(r'"at":"(\d+)', out)[1]); text = src.split("\n"); t = text[line-1]
                depth = lambda x: len(x) - len(x.lstrip("\t"))
                around, d = [], depth(t)
                for x in reversed(text[:line-1]):
                    if x.strip() and depth(x) < d: around.append(x.strip()); d = depth(x)
                loop = any(x.startswith(("for ", "while ")) for x in around)
                marked = line > HEAD.count("\n") and "=>" not in t and not t.strip().startswith("}") and not loop
                if marked: text[line-1] = "\t"*depth(t) + 'print("@@")\n' + t
                g = f + ".fdg"; open(g, "w").write("\n".join(text))
            runs = [call(o.old, "run", *m, g, *["x"]*k) for k in (0, 1, 3) for m in ([], ["--interpret"])]
            stop = [re.search(r'"code":"(FDG1\d\d\d)","message":"((?:[^"\\]|\\.)*)","at":"(\d+)', r[1]) if r[0] == 101 else None for r in runs]
            if all(s and s[1] == "FDG1028" for s in stop): res["always_fails"] = 1
            if said:
                res["reported"] = 1
                clause = said[1].split(" always fails here")[0]
                vals = said[1].split(": ", 1)[1] if ": " in said[1] else ""
                exact = "(" not in vals.replace("len(", "").replace("old(", "")
                hit = False
                # every run stops at a contract, some at one inside the reported statement, before the reported clause:
                # the program is refused with reason, only the place is not the first
                sure = all(s and s[1] == "FDG1028" for s in stop); before = False
                for r, s in zip(runs, stop):
                    if not s: keep = True; continue # it ran to its end, or exit()
                    same = s[2].split(" failed")[0] == clause
                    hit |= same
                    # the reported place was reached: the error is there, with the same values
                    if marked and "@@" in r[1] and int(s[3]) != line + 1 and not (same and not s[2].startswith("requires")):
                        if sure and int(s[3]) <= HEAD.count("\n"): before = True
                        else: keep = True
                    if marked and "@@" in r[1] and same and exact and s[2].split(": ", 1)[-1] != vals: keep = True
                if hit: res["seen"] = 1
                if before and not keep: res["earlier"] = 1
                if not keep: os.remove(g)
        if keep: res["bad"] = 1; print(f"BAD seed {seed}: {f}: {out[:300]}", flush=True)
        else: os.remove(f)
        return res
    end, seed = time.time() + o.seconds, o.seed
    with ThreadPoolExecutor(o.jobs) as ex:
        while time.time() < end:
            for r in ex.map(one, range(seed, seed + 200)):
                for k, v in r.items(): count[k] += v
            seed += 200
            if seed % 20000 < 200: print(json.dumps(count), flush=True)
    print(json.dumps(count)); sys.exit(count["bad"] > 0)

if __name__ == "__main__": main()
