#!/usr/bin/env python3
"""Random nested loops that replace texts, arrays, maps and fields of older data while the rounds around them hold the old ones.
The interpreter says what is right. usage: holdfuzz.py OUT COUNT SEED RELEASE_EVERY fledge..."""
import os, random, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
HEAD = '''struct Tag { name: str, n: int }
struct Box { text: str, rows: [int], names: [str], by: {str: int}, tag: Tag, grid: [[int]], opt: str? }
enum Ev { Nothing, Say(str), Many([str]) }
fn same(s: str) -> str = s
fn pick(a: str, b: str, k: int) -> str { return k%2==0 ? a : b }
fn sames(a: [int]) -> [int] = a
fn sum(a: [int]) -> int { var s = len(a) ; for x in a { s = (s*31+x)%1000003 } return s }
fn dig(a: str) -> int { var s = len(a) ; for x in a { s = (s*31+x)%1000003 } return s }
fn digs(a: [str]) -> int { var s = len(a) ; for x in a { s = (s*31+dig(x))%1000003 } return s }
fn digm(a: {str: int}) -> int { var s = len(a) ; for k in keys(a) { s = (s*31+dig(k)+a[k])%1000003 } return s }
'''.replace(" ; ", "\n\t").replace("{ var s", "{\n\tvar s").replace(" } return s }", " }\n\treturn s\n}").replace("{ return k%2==0 ? a : b }", "{\n\treturn k%2==0 ? a : b\n}")
class G:
    def __init__(s, seed):
        s.r = random.Random(seed); s.n = 0; s.o = []
        s.S = ["v", "u"]; s.A = ["r"]; s.N = ["h"]; s.M = ["m"]; s.I = []; s.T = []; s.E = []; s.O = []
        s.few = s.r.random() < .5
        s.kinds = s.r.sample(range(16), s.r.randint(2, 6)) if s.few else list(range(16))
        # mostly: what the inner loop replaces is of one or two kinds, so that its rounds may free it
        if s.r.random() < .6: s.kinds = s.r.choice([[0, 2, 15], [0, 2, 3, 15], [1, 2, 3, 15], [2, 6, 15], [2, 3, 11, 15], [2, 4, 11], [5, 2, 15], [0, 2, 8], [2, 14], [3, 9], [4, 11, 15], [7, 15, 2], [13, 2, 15]])
        s.funs = s.r.random() < .3
    def new(s, p): s.n += 1; return f"{p}{s.n}"
    def i(s): return s.r.choice(s.I + [str(s.r.randint(0, 9))])
    def str(s, d=0):
        r = s.r; k = r.randint(0, 11)
        if k < 5: return r.choice(s.S + ["b.text", "b.tag.name"])
        if k == 5: return f"same({s.str(1)})"
        if k == 6: return f"pick({s.str(1)}, {s.str(1)}, {s.i()})"
        if k == 7: return f"at(h, {s.i()})" if 0 else f'h[{s.i()}%len(h)]'
        if k == 8: return f'$"t{{{s.i()}}}"'
        if k == 9 and d == 0: return f"({s.str(1)})+str({s.i()})"
        if k == 10: return f'{r.choice(s.N)}[0]'
        return '"lit"' if r.random() < .3 else r.choice(s.S)
    def hold(s, t):
        r = s.r; k = r.randint(0, 9)
        if k < 4: n = s.new("s"); s.o.append(f"{t}let {n} = {s.str()}"); s.S.append(n)
        elif k == 4: n = s.new("a"); s.o.append(f"{t}let {n} = {r.choice(s.A + ['b.rows', 'b.grid[0]', 'sames(r)'])}"); s.A.append(n)
        elif k == 5: n = s.new("n"); s.o.append(f"{t}let {n} = {r.choice(s.N[:1] + ['b.names', '[%s, %s]' % (s.str(), s.str()), 'keys(m)', 'keys(b.by)'])}"); s.N.append(n) if 0 else s.T.append(("digs", n))
        elif k == 6: n = s.new("g"); s.o.append(f"{t}let {n} = {r.choice(['b.tag', 'Tag { name: %s, n: %s }' % (s.str(), s.i())])}"); s.T.append(("dig", n + ".name"))
        elif k == 7: n = s.new("o"); s.o.append(f"{t}let {n}: str? = {r.choice(['b.opt', s.str()])}"); s.O.append(n)
        elif k == 8: n = s.new("e"); s.o.append(f"{t}let {n} = {r.choice(['Say(%s)' % s.str(), 'Many([%s])' % s.str()])}"); s.E.append(n)
        else: n = s.new("m"); s.o.append(f"{t}let {n} = {r.choice(['m', 'b.by'])}"); s.T.append(("digm", n))
    def store(s, t):
        r = s.r; k = r.choice(s.kinds); v = r.choice(["v", "u"])
        a = lambda: r.choice([f"[{s.i()}, {s.i()}]", f"[{s.i()}]", r.choice(s.A), "sames(b.rows)"])
        s.o.append(t + [f"{v} = {v}", f"{v} = {s.str()}", f"{v} = {v}+str({s.i()})", f"{v} += {s.str()}", f"r = {a()}", f"b.text = {s.str()}", f"b.rows = {a()}",
            f"h[{s.i()}%len(h)] = {s.str()}", f"m[{s.str()}] = {s.i()}", f"b.names = [{s.str()}, {s.str()}]", f"b.tag = Tag {{ name: {s.str()}, n: {s.i()} }}",
            f"b.grid[0] = {a()}", f"push(h, {s.str()})", f"b.opt = {s.str()}", f"b.by = {{ {s.str()}: {s.i()} }}", f"r = [{s.i()}, {s.i()}]"][k])
    def show(s, t, marks):
        out = [f"dig({x})" for x in s.S[marks[0]:]] + [f"sum({x})" for x in s.A[marks[1]:]] + [f"{f}({x})" for f, x in s.T[marks[2]:]]
        for o in s.O[marks[3]:]: s.o.append(f"{t}if let z = {o} {{ print(dig(z)) }}")
        for e in s.E[marks[4]:]: s.o += [f"{t}match {e} {{", f"{t}\tSay(z) => {{ print(dig(z)) }}", f"{t}\tMany(z) => {{ print(digs(z)) }}", f"{t}\t_ => {{}}", f"{t}}}"]
        if out: s.o.append(f"{t}print({'+'.join(out)})")
    def loop(s, d, t):
        r = s.r; x = s.new("i"); marks = [len(s.S), len(s.A), len(s.T), len(s.O), len(s.E)]; ni = len(s.I)
        k = r.randint(0, 6)
        s.o.append(f"{t}for {x} in " + ([f"0..{r.choice([2, 3, 5, 12] if d > 1 else [3, 9, 30])}"] * 4 + [r.choice(s.S), r.choice(s.A), "b.rows"])[k] + " {"); s.I.append(x)
        u = t + "\t"
        for _ in range(r.randint(0, 2)): s.hold(u)
        for _ in range(r.randint(0, 2)): s.store(u)
        inner = [len(s.S), len(s.A), len(s.T), len(s.O), len(s.E)]
        if d > 1:
            for _ in range(r.choice([1, 1, 2])): s.loop(d - 1, u)
        else:
            for _ in range(r.randint(2, 5)): s.store(u)
            if r.random() < .3: s.hold(u); s.store(u)
        if r.random() < .3: s.store(u)
        s.show(u, marks)
        if d == 1 or r.random() < .5: s.o += [f"{u}if len(v)>90 {{ v = \"z\" }}", f"{u}if len(u)>90 {{ u = \"y\" }}"]
        # a store into h would count texts among what the loop frees, so only where it can grow
        if 12 in s.kinds and (d == 1 or r.random() < .5): s.o.append(f"{u}if len(h)>9 {{ h = [\"h\"] }}")
        s.o.append(t + "}")
        del s.S[marks[0]:], s.A[marks[1]:], s.T[marks[2]:], s.O[marks[3]:], s.E[marks[4]:], s.I[ni:]
    def text(s):
        s.o = [HEAD + "fn main() {", '\tvar v = "abc"', '\tvar u = "de"', "\tvar r: [int] = [1]", '\tvar h: [str] = ["h", "hh"]', "\tvar m: {str: int} = {}",
               '\tlet b = Box { text: "tx", rows: [3, 4], names: ["n"], by: { "k": 1 }, tag: Tag { name: "tag", n: 0 }, grid: [[5, 6]], opt: none }']
        for _ in range(s.r.choice([1, 1, 2])): s.loop(s.r.choice([2, 2, 3]), "\t")
        s.o += ["\tprint(dig(v)+dig(u)+sum(r)+digs(h)+digm(m)+dig(b.text)+sum(b.rows)+digs(b.names)+dig(b.tag.name)+sum(b.grid[0])+digm(b.by))", "}"]
        return "\n".join(s.o) + "\n"
out, count, seed, every, names = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), sys.argv[5:]
os.makedirs(out, exist_ok=True)
def go(c):
    try: p = subprocess.run(c, capture_output=True, timeout=60); return p.returncode, p.stdout
    except subprocess.TimeoutExpired: return "slow", b""
def one(n):
    f = f"{out}/{n}.fdg"; open(f, "w").write(G(n).text()); bad = []
    c = go([names[0], "check", f])
    if c[0]: os.remove(f); return n, "refused " + c[1].decode()[:300], []
    want = go([names[0], "run", "--interpret", f])
    if want[0] == "slow": return n, "slow", []
    for name in names:
        who = name.split("/")[-2]
        if go([name, "run", f]) != want: bad.append(who + " run")
        if n % every == 0:
            for how in ([], ["--release"]):
                x = f"{f}.{who}"
                if go([name, "build", *how, f, "-o", x])[0] == 0:
                    if go([x]) != want: bad.append(who + (" release" if how else " fast"))
                    os.remove(x)
                else: bad.append(who + " no build")
    return n, "", bad
res = {}; refused = []; bads = {}
with ThreadPoolExecutor(os.cpu_count()) as ex:
    for n, why, bad in ex.map(one, range(seed, seed + count)):
        if why: refused.append((n, why))
        for b in bad: bads.setdefault(b, []).append(n)
print(f"HOLD {count} programs, refused or slow {len(refused)}: {refused[:2]}")
for b, l in sorted(bads.items()): print(f"HOLD {b}: {len(l)} differ, {l[:6]}")
