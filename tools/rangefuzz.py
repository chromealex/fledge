#!/usr/bin/env python3
"""Fuzzing of the ranges that let backends leave out checks (src/loop_ranges.rs, the `if` narrowing of the checker,
the index proofs of Cranelift): random functions of int and long variables with loops, `continue`, `break`, `if`,
`assert`, nesting and array items, near the ends of int. The interpreter checks every operation; `fledge run` and
`build --release` leave checks out where ranges say they cannot fail. All three must print the same, and stop with
the same error code at the same line. A program that differs is kept in --out.
Usage: tools/rangefuzz.py [--fledge FLEDGE] [--seconds N] [--jobs N] [--seed N] [--out DIR]
"""
import argparse, json, os, random, re, subprocess, tempfile, time
from concurrent.futures import ThreadPoolExecutor

BIG = ["2147483647", "2147483600", "-2147483600", "-2147483648", "1073741824", "65536", "46341"]
ARGS = [["3", "5", "7"], ["0", "-1", "40"], ["2147483600", "100", "3"], ["-2147483600", "-7", "12"],
        ["2147483647", "2147483647", "1"], ["46340", "46341", "20"], ["1073741823", "1073741825", "9"],
        ["5", "-3", "2147483647"], ["2147483640", "7", "2147483646"], ["-2147483641", "3", "-2147483648"]]


class Gen:
    def __init__(self, r):
        self.r = r

    def const(self):
        r = self.r
        if r.random() < 0.04:
            return r.choice(BIG)
        return str(r.choice([0, 1, 2, 3, 4, 7, 10, 100, -1, -3, 1000]))

    def expr(self, vs, d=0):
        r = self.r
        k = r.random()
        if d > 2 or k < 0.35:
            return r.choice(vs + ["a", "b", "n"]) if r.random() < 0.7 else self.const()
        if k < 0.75:
            op = r.choice(["+", "-", "*", "+", "-", "+", "-", "/", "%"])
            x, y = self.expr(vs, d + 1), self.expr(vs, d + 1)
            if op in "/%":
                y = str(r.choice([2, 3, 7, -2]))
            return f"({x}{op}{y})"
        if k < 0.85:
            return f"{r.choice(['min', 'max'])}({self.expr(vs, d + 1)}, {self.expr(vs, d + 1)})"
        if k < 0.92:
            return "len(xs)"
        return f"-{self.expr(vs, d + 1)}"

    def cond(self, vs):
        r = self.r
        c = f"{r.choice(vs)}{r.choice(['<', '<=', '>', '>=', '!=', '=='])}{self.expr(vs, 1)}"
        if r.random() < 0.2:
            c = f"{c}{r.choice(['&&', '||'])}{r.choice(vs)}{r.choice(['<', '>', '>='])}{self.expr(vs, 2)}"
        if r.random() < 0.1:
            c = f"!({c})"
        return c

    def stmts(self, vs, ind, loop, d, out, ro=(), most=4, k0=None):
        """vs: the variables that may change; ro: loop variables, only read. k0: the kind of the first statement."""
        r = self.r
        for m in range(r.randint(1, most)):
            k = k0 if m == 0 and k0 is not None else r.random()
            t = "\t" * ind
            v = r.choice(vs)
            rs = vs + list(ro)
            if k < 0.3:
                op = r.choice(["+=", "-=", "=", "+=", "*="])
                e = self.const() if op != "=" and r.random() < 0.6 else self.expr(rs)
                if op == "*=":
                    e = str(r.choice([2, 3, -1]))
                out.append(f"{t}{v} {op} {e}")
            elif k < 0.45 and d < 3:
                g = f"g{len(out)}_{ind}"
                lv = r.choice(vs)
                out.append(f"{t}var {g} = 0")
                bound = r.choice(["n", "a", "b", "n-1", "a+1", self.expr(rs, 1)])
                cmp = r.choice(['<', '<=', '>', '>=', '!='])
                # mostly the loops of programs: the condition tells which way the variable goes, and only the last
                # line changes it
                up = cmp in "<=" if r.random() < 0.8 else r.random() < 0.5
                out.append(f"{t}while {lv}{cmp}{bound} {{")
                out.append(f"{t}\t{g} += 1")
                out.append(f"{t}\tif {g}>50 {{ break }}")
                inner = [v for v in vs if v != lv] if r.random() < 0.7 else vs
                if inner:
                    self.stmts(inner, ind + 1, True, d + 1, out, tuple(ro) + ((lv,) if lv not in inner else ()))
                out.append(f"{t}\t{lv} {'+=' if up else '-='} {r.choice(['1', '1', '2', '3', '7'])}")
                out.append(f"{t}}}")
            elif k < 0.55 and d < 3:
                i = f"i{len(out)}"
                out.append(f"{t}for {i} in {self.expr(rs, 2)}..{self.expr(rs, 2)} {{")
                g = f"g{len(out)}_{ind}"
                out.insert(len(out) - 1, f"{t}var {g} = 0")
                out.append(f"{t}\t{g} += 1")
                out.append(f"{t}\tif {g}>{r.randint(1, 40)} {{ break }}")
                self.stmts(vs, ind + 1, True, d + 1, out, tuple(ro) + (i,))
                out.append(f"{t}}}")
            elif k < 0.7 and d < 4:
                out.append(f"{t}if {self.cond(rs)} {{")
                self.stmts(vs, ind + 1, loop, d + 1, out, ro)
                if r.random() < 0.5:
                    out.append(f"{t}}} else {{")
                    self.stmts(vs, ind + 1, loop, d + 1, out, ro)
                out.append(f"{t}}}")
            elif k < 0.78 and loop:
                out.append(f"{t}if {self.cond(rs)} {{ {r.choice(['continue', 'break'])} }}")
            elif k < 0.86:
                if r.random() < 0.5:
                    out.append(f"{t}s += xs[{r.choice(rs)}]")
                else:
                    e = r.choice(rs) + r.choice(["", "+1", "-1", "*2", "+2"])
                    lo = r.choice([">=0", ">0", ">=1", ">-1"])
                    hi = r.choice(["<len(xs)", "<=len(xs)", "<len(xs)-1", "+1<len(xs)"])
                    out.append(f"{t}if {e}{lo} && {e}{hi} {{ s += xs[{e}] }}")
            elif k < 0.9:
                out.append(f"{t}assert {self.cond(rs)}")
            elif k < 0.95:
                out.append(f"{t}let c{len(out)} = {self.expr(rs)}")
                out.append(f"{t}s += c{len(out) - 1}")
            else:
                out.append(f"{t}s = s+{r.choice(rs)}")

    def func(self, i):
        r = self.r
        n = r.randint(2, 4)
        vs = [f"v{j}" for j in range(n)]
        out = [f"fn f{i}(a: int, b: int, n: int, xs: [int]) -> long {{"]
        for v in vs:
            near = r.choice(["n", "a", "b"]) + r.choice(["-1", "-3", "-7", "+2", "-100", ""])
            out.append(f"\tvar {v} = {near if r.random() < 0.4 else self.expr(['a', 'b', 'n'])}")
        out.append("\tvar s: long = 0")
        body = []
        self.stmts(vs, 1, False, 0, body, most=6, k0=0.4)
        out += body
        out.append(f"\treturn s+{'+'.join(vs)}")
        out.append("}")
        return "\n".join(out)

    def program(self, k):
        fs = [self.func(i) for i in range(k)]
        calls = "\n".join(f"\tif w=={i} {{ print(f{i}(a, b, n, xs)) }}" for i in range(k))
        main = f"""fn main() {{
	let g = args()
	let w = int(g[0])
	let a = int(g[1])
	let b = int(g[2])
	let n = int(g[3])
	let xs: [int] = array(max(0, min(n, 64)), 1)
	for i in 0..len(xs) {{ xs[i] = i*3-5 }}
{calls}
}}"""
        return "\n\n".join(fs + [main]) + "\n"


def outcome(cmd):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=5)
    except subprocess.TimeoutExpired:
        return "timeout"
    # `fledge run` writes the warnings of the check to stderr as {"ok":true,...}; a built program has none
    err = "\n".join(l for l in p.stderr.splitlines() if not l.startswith('{"ok":true'))
    o = (p.stdout + err).strip()
    m = re.search(r'"code":"(FDG\d+)".*?"at":"?(\d+)', o)
    return f"{m.group(1)} line {m.group(2)}" if m else o


stats = {}


def one(fledge, seed, out):
    g = Gen(random.Random(seed))
    k = 4
    src = g.program(k)
    with tempfile.TemporaryDirectory() as d:
        f = os.path.join(d, "p.fdg")
        open(f, "w").write(src)
        chk = subprocess.run([fledge, "check", f], capture_output=True, text=True)
        if '"ok":true' not in chk.stdout:
            return "invalid", None
        bins = []
        for name, flags in [("build", []), ("build --release", ["--release"])]:
            o = os.path.join(d, name.replace(" ", ""))
            b = subprocess.run([fledge, "build"] + flags + [f, "-o", o], capture_output=True, text=True)
            if b.returncode:
                return "bad", f"{name} failed: {b.stdout[:300]}"
            bins.append((name, [o if os.path.exists(o) else o + ".exe"]))
        for w in range(k):
            for a in ARGS:
                args = [str(w)] + a
                want = outcome([fledge, "run", "--interpret", f] + args)
                kind = want.split(" ")[0] if want.startswith("FDG") else "value"
                stats[kind] = stats.get(kind, 0) + 1
                for name, cmd in [("run", [fledge, "run", f] + args)] * (w == 0) + [(n, c + args) for n, c in bins]:
                    got = outcome(cmd)
                    if got != want and "timeout" not in (got, want):
                        os.makedirs(out, exist_ok=True)
                        keep = os.path.join(out, f"seed{seed}.fdg")
                        open(keep, "w").write(src)
                        return "bad", f"{keep} {' '.join(args)}: interpreter {want!r}, {name} {got!r}"
    return "ok", None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--fledge", default="target/release/fledge")
    ap.add_argument("--seconds", type=int, default=60)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--seed", type=int, default=int(time.time()))
    ap.add_argument("--out", default="target/rangefuzz")
    o = ap.parse_args()
    fledge = os.path.abspath(o.fledge)
    end = time.time() + o.seconds
    count, bad, seed = {}, [], o.seed
    with ThreadPoolExecutor(o.jobs) as ex:
        while time.time() < end and len(bad) < 5:
            seeds = list(range(seed, seed + o.jobs))
            seed += o.jobs
            for kind, msg in ex.map(lambda s: one(fledge, s, o.out), seeds):
                count[kind] = count.get(kind, 0) + 1
                if msg:
                    bad.append(msg)
                    print("FAIL", msg, flush=True)
    print(json.dumps({"programs": count, "first_seed": o.seed, "next_seed": seed, "outcomes": globals()["stats"]}))
    exit(1 if bad else 0)


if __name__ == "__main__":
    main()
