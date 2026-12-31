#!/usr/bin/env python3
"""Random loops that put items of arrays and maps back into the same or another place, put other arrays there, hold old ones and now
and then `delete`. The interpreter says what is right. usage: backfuzz.py OUT COUNT SEED RELEASE_EVERY fledge..."""
import os, random, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
HEAD = '''struct U {
	id: int
	name: str
	data: [int]
}
struct B {
	items: [U]
	by: {int: U}
	names: [str]
	rows: [[int]]
	nums: {int: int}
	one: U
}
struct W {
	a: B
	b: B
	list: [B]
}
fn u(n: int) -> U { return U { id: n, name: $"n{n}", data: [n, n+1] } }
fn mk(n: int) -> B { return B { items: [u(n), u(n+1), u(n+2)], by: { 0: u(n), 1: u(n+3) }, names: [$"a{n}", $"b{n}"], rows: [[n], [n, 2]], nums: { n: 1 }, one: u(n+5) } }
fn du(x: U) -> int {
	var s = x.id*7+len(x.name)
	for c in x.name { s = (s*31+c)%1000003 }
	for d in x.data { s = (s*31+d)%1000003 }
	return s
}
fn db(b: B) -> int {
	var s = du(b.one)
	for x in b.items { s = (s*31+du(x))%1000003 }
	for k in keys(b.by) { s = (s*31+k+du(b.by[k]))%1000003 }
	for n in b.names { for c in n { s = (s*31+c)%1000003 } }
	for r in b.rows { for d in r { s = (s*31+d)%1000003 } }
	for k in keys(b.nums) { s = (s*31+k+b.nums[k])%1000003 }
	return s
}
'''
class G:
    def __init__(s, seed):
        s.r = random.Random(seed); s.n = 0; s.o = []; s.U = []; s.AU = []; s.S = []; s.I = []; s.funs = []; s.nf = 0
        s.B = ["w.a", "w.b", "w.list[0]", "w.list[1]"]
        s.quiet = s.r.random() < .5; n = 22; s.kinds = s.r.sample(range(n), s.r.randint(2, 6)) if s.r.random() < .75 else list(range(n))
        # mostly few kinds of stores, and items that are new or of the same array: only then may a loop free
        s.clean = s.r.random() < .7
        if s.clean: s.kinds = s.r.sample([0, 0, 3, 6, 7, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19], s.r.randint(1, 4)) + s.r.sample([0, 6, 11, 13, 15, 16, 17], 1)
        s.few = s.r.sample(s.B, s.r.randint(1, 3)); s.delete = s.r.random() < .3
    def new(s, p): s.n += 1; return f"{p}{s.n}"
    def b(s): return s.r.choice(s.few if s.r.random() < .8 else s.B)
    def i(s): return s.r.choice(s.I + ["0", "1", "2", "3"])
    def ix(s): return s.r.choice(["0", "1", f"{s.i()}%2"])
    def arr(s): return s.r.choice(s.AU) if s.AU and s.r.random() < .4 else s.b() + ".items"
    def item(s, reading=False):
        r = s.r; k = r.randint(0, 9)
        if s.clean and not reading: return f"u({s.i()}+{r.randint(1, 90)})"
        if s.U and k < 4: return r.choice(s.U)
        if k < 7: return f"{s.arr()}[{s.ix()}]"
        if k == 7: return f"{s.b()}.by[{s.ix()}]"
        if k == 8: return f"u({s.i()}+{r.randint(1, 90)})"
        return s.b() + ".one"
    def text(s): return s.r.choice(s.S + [f"{s.b()}.names[{s.ix()}]", f'$"t{{{s.i()}}}"', f"{s.item(True)}.name"])
    def let(s, t):
        r = s.r; k = r.randint(0, 9)
        if s.clean and r.random() < .3:
            n = s.new("a"); s.o.append(f"{t}let {n} = {s.i()}%2==0 ? {s.b()}.items : {s.b()}.items"); s.AU.append(n); s.o.append(f"{t}{n}[0] = {n}[1]"); s.o.append(f"{t}{n}[0].id += {s.i()}+1"); return
        if k < 5: n = s.new("x"); s.o.append(f"{t}let {n} = {s.item(True)}"); s.U.append(n)
        elif k < 7:
            n = s.new("a"); y = s.b() + ".items"; z = s.b() + ".items"
            s.o.append(f"{t}let {n} = " + r.choice([y, f"{s.i()}%2==0 ? {y} : {z}", f"filter({y}, q => q.id%3!=0 || true)", f"[{s.item()}, {s.item()}]", f"copy({y})"])); s.AU.append(n)
        elif k < 9: n = s.new("s"); s.o.append(f"{t}let {n} = {s.text()}"); s.S.append(n)
        else: n = s.new("m"); s.o.append(f"{t}let {n} = map(range(0, {r.choice([3, 40])}), k => [k, {s.i()}])"); s.o.append(f"{t}{s.b()}.one.id += len({n})")
    def store(s, t):
        r = s.r; k = r.choice(s.kinds); b = s.b(); c = s.b(); a = s.arr(); q = s.ix(); p = s.ix()
        x = [f"{a}[{q}] = {a}[{p}]", f"{a}[{q}] = {s.item()}", f"{b}.items = {c}.items", f"{b}.by[{q}] = {b}.by[{p}]", f"{b}.by[{q}] = {s.item()}", f"{b}.one = {s.item()}",
            f"{b}.items = [{s.item()}, {s.item()}, {s.item()}]", f"{b}.names[{q}] = {b}.names[{p}]", f"{b}.names[{q}] = {s.text()}", f"{b}.rows[{q}] = {b}.rows[{p}]", f"{b}.rows[{q}] = [{s.i()}, {s.i()}]",
            f"{a}[{q}].id += {s.i()}", f"{a}[{q}].name = {s.text()}", f"{a}[{q}].data = [{s.i()}, 5]", f"{b}.items = filter({b}.items, z => z.id>=0)", f"{b} = mk({s.i()}+{r.randint(1, 50)})",
            None, None, f"{b}.nums = {{}}\n{t}for k in 0..{r.choice([3, 5, 9])} {{ {b}.nums[k] = k+{s.i()} }}", f"{b}.by = {{ 0: {s.item()}, 1: {s.item()} }}", f"{b}.one.data = {b}.rows[{q}]", f"w.list[{r.randint(0, 1)}] = {c}"][k]
        if k == 16: # swap
            v = s.new("t"); x = f"let {v} = {a}[{q}]\n{t}{a}[{q}] = {a}[{p}]\n{t}{a}[{p}] = {v}"
        if k == 17: # an item goes back after another array came
            v = s.new("t"); y = r.choice([".items", ".by", ".names", ".rows"]); m = r.choice([f"{b}{y} = {c}{y}", f"w.list[0] = {c}", f"{b}{y}[{p}] = {b}{y}[{q}]"])
            x = f"let {v} = {b}{y}[{q}]\n{t}{m}\n{t}{b}{y}[{p}] = {v}"
        s.o.append(t + x)
    def fun(s, t):
        """a function that takes an item, changes the array and puts the item back; it may call itself, so it does not stand in the loop"""
        r = s.r; s.nf += 1; f = f"put{s.nf}"; y = r.choice(["items", "by", "names", "rows"])
        o = [f"fn {f}(b: B, w: W, more: int) {{", "\tif more>0 {", f"\t\t{f}(b, w, more-1)", "\t\treturn", "\t}", f"\tlet x = b.{y}[{r.randint(0, 1)}]"]
        o += [f"\t{l}" for l in r.sample([f"b.{y} = w.a.{y}", f"b.{y} = w.b.{y}", f"b.{y}[0] = b.{y}[1]", "w.list[0] = b", "b.one = w.a.items[0]", f"w.a.{y} = w.b.{y}"], r.randint(0, 2))]
        o += [f"\tb.{y}[{r.randint(0, 1)}] = x", "}"]; s.funs.append("\n".join(o))
        v = s.b()
        if r.random() < .5: v = s.new("n"); s.o.append(f"{t}let {v} = mk({s.i()})")
        s.o.append(f"{t}{f}({v}, w, {r.randint(0, 2)})"); s.o.append(f"{t}print(db({v}))")
    def loop(s, d, t):
        r = s.r; x = s.new("i"); m = [len(s.U), len(s.AU), len(s.S), len(s.I)]; u = t + "\t"
        if r.random() < .15:
            y = s.new("e"); s.o.append(f"{t}for {y} in {s.b()}.items {{"); s.U.append(y)
        else: s.o.append(f"{t}for {x} in 0..{r.choice([2, 3, 6]) if d > 1 else r.choice([3, 6, 12])} {{"); s.I.append(x)
        for _ in range(r.randint(0, 1 if s.quiet else 3)): s.let(u) if r.random() < .6 else s.store(u)
        if d > 1:
            s.loop(d - 1, u)
        for _ in range(r.randint(1, 4)):
            z = r.random(); s.fun(u) if z < (.05 if s.quiet else .12) else s.let(u) if z < (.1 if s.quiet else .3) else s.store(u)
        if s.delete and r.random() < .5: v = s.new("d"); s.o += [f"{u}let {v} = [1, 2]", f"{u}delete {v}"]
        out = [f"du({v})" for v in s.U[m[0]:]] + [f"du({v}[0])" for v in s.AU[m[1]:]] + [f"len({v})" for v in s.S[m[2]:]] + ["db(w.a)", "db(w.b)", "db(w.list[0])", "db(w.list[1])"]
        for v in s.S[m[2]:]: s.o.append(f"{u}print({v})")
        s.o.append(f"{u}print({', '.join(out)})"); s.o.append(t + "}")
        del s.U[m[0]:], s.AU[m[1]:], s.S[m[2]:], s.I[m[3]:]
    def text_all(s):
        s.o = []
        for _ in range(s.r.choice([1, 1, 2])): s.loop(s.r.choice([1, 2, 2, 3]), "\t")
        s.o.append("\tprint(db(w.a), db(w.b), db(w.list[0]), db(w.list[1]))")
        return HEAD + "".join(f + "\n" for f in s.funs) + "fn main() {\n\tlet w = W { a: mk(1), b: mk(20), list: [mk(40), mk(60)] }\n" + "\n".join(s.o) + "\n}\n"
out, count, seed, every, names = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), sys.argv[5:]
os.makedirs(out, exist_ok=True)
def go(c):
    try: p = subprocess.run(c, capture_output=True, timeout=60); return p.returncode, p.stdout
    except subprocess.TimeoutExpired: return "slow", b""
def one(n):
    f = f"{out}/{n}.fdg"; open(f, "w").write(G(n).text_all()); bad = []
    c = go([names[0], "check", f])
    if c[0]: return n, "refused " + c[1].decode()[:400], []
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
    return n, "ok" if want[0] == 0 else "stops", bad
refused = []; bads = {}; stops = 0
with ThreadPoolExecutor(os.cpu_count()) as ex:
    for n, why, bad in ex.map(one, range(seed, seed + count)):
        if why == "stops": stops += 1
        elif why != "ok": refused.append((n, why))
        for b in bad: bads.setdefault(b, []).append(n)
print(f"BACK {count} programs, {stops} end with an error, refused or slow {len(refused)}: {refused[:2]}")
for b, l in sorted(bads.items()): print(f"BACK {b}: {len(l)} differ, {l[:8]}")
