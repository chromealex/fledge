#!/usr/bin/env python3
"""Random well-typed Fledge programs for the differential fuzzer (tools/difffuzz/run.py).

    gen.py SEED [--no-modules]      prints one program; the same seed gives the same program

Programs are deterministic: no clocks, no unseeded random, no output of threads in an order that can change.
Expressions may hit runtime errors (overflow, division by zero, index): all modes must stop the same way.
"""
import os, re, random
import sys

INT, LONG, U64, F64, F32, BOOL, STR = "int", "long", "u64", "f64", "f32", "bool", "str"
PRINTABLE = [INT, LONG, U64, F64, F32, BOOL, STR]


def arr(t):
    return ("arr", t)


def mp(k, v):
    return ("map", k, v)


def opt(t):
    return ("opt", t)


def res(t):
    return ("res", t)


def fnt(ps, r):
    return ("fn", tuple(ps), r)


def tn(t):
    if isinstance(t, str):
        return t
    k = t[0]
    if k == "arr":
        return "[" + tn(t[1]) + "]"
    if k == "map":
        return "{" + tn(t[1]) + ": " + tn(t[2]) + "}"
    if k == "opt":
        return tn(t[1]) + "?"
    if k == "res":
        return tn(t[1]) + "!"
    if k in ("struct", "enum", "kind"):
        return t[1]
    if k == "fn":
        return "fn(" + ", ".join(tn(a) for a in t[1]) + ") -> " + tn(t[2])
    raise ValueError(t)


def q(s):
    return '"' + s + '"'


# bodies of string literals, as written in the source
STRS = ["", "a", "abc", "hello world", "x,y,,z", "héllo", "日本語", "tab\\there", "q\\\"uote", "back\\\\slash",
        "  pad  ", "UPPER lower", "a-b-c", "0", "42", "-17", "3.25", "1e3", "line\\nbreak", "{x}", "{", "}",
        "%d%s", "aaaa", "abcabcabc", "nul\\0in", "ü", "emoji 😀", " ", ",", "a.b.c", "Zz", "9999999999", "\\r\\n"]
SEPS = [",", "-", " ", ".", "ab", "😀", "c", "\\n"]
F64S = ["0.0", "1.0", "0.5", "0.1", "2.5", "-1.5", "3.14159", "1e10", "1e-7", "100.25", "-0.0", "1e300",
        "123456789.125", "0.3", "7.0", "1e15", "2.0e-3", "6.02e23", "1e16", "0.000123", "-2.75", "1e-310", "4503599627370497.0"]


F32S = ["0.0", "1.0", "0.5", "2.5", "-1.5", "0.25", "100.0", "3.0", "1e10", "-0.0", "7.75", "0.1", "1e30"]

SIZED = {"u8": (0, 255), "i8": (-128, 127), "u16": (0, 65535), "i16": (-32768, 32767), "u32": (0, 4294967295)}
VECS = ["vec2", "vec3", "vec4"]


def lib_file(r, name):
    """A second file mixing GPU-style code (vectors, a compute kernel, u32 buffers) with sized integer fields and
    arrays used on the CPU: a whole class of bugs (u32 typed as the GPU u32 once vectors appear) hid here.
    Gives (source of NAME.fdg, lines for main)."""
    vt = r.choice(VECS)
    n = int(vt[-1])
    fields = []
    for j in range(r.randint(2, 6)):
        fields.append((f"s{j}", r.choice(list(SIZED) + ["int", "float", vt])))
    if not any(t == vt for _, t in fields):
        fields.append(("vv", vt))
    lanes = "xyzw"[:n]
    k = r.randint(1, 9)
    src = [f"struct P {{", "\tn: int", "\tk: u32", "\ts: float", "}", "struct Rec {"]
    src += [f"\t{f}: {t}" for f, t in fields]
    src += ["}"]
    op = r.choice(["+", "*", "^", "|"])
    src += [f"@compute({r.choice([1, 8, 64])})",
            "fn kern(@builtin(global_invocation_id) id: uvec3, p: P, out: [u32], fl: [float]) {",
            "\tlet i = int(id.x)",
            "\tif i >= p.n {", "\t\treturn", "\t}",
            f"\tlet v = {vt}(" + ", ".join(["float(i)", "p.s", "1.5", "-0.25"][:n]) + f") * {r.choice(['2.0', '0.5', '-1.0'])}",
            f"\tout[i] = (p.k {op} u32(i) + u32({r.randint(0, 99)})) % u32({r.choice([7, 1000, 65536])})",
            f"\tfl[i] = dot(v, {vt}({r.choice(['0.5', '1.0', '-2.0'])})) + length(v.{lanes[:2]}) + {r.choice(['floor', 'fract', 'abs', 'sqrt'])}(v.{lanes[0]})",
            "}"]
    body = []
    for f, t in fields:
        x = r.randint(-3, 300)
        if t in SIZED:
            lo, hi = SIZED[t]
            if r.random() < 0.97:
                body.append(f"\tr.{f} = (r.{f} + x * {x}) % {hi + 1}" if lo == 0 else f"\tr.{f} = (r.{f} + x) % {hi}")
            else:
                body.append(f"\tr.{f} = r.{f} * {r.randint(2, 70000)} + x")
        elif t == "int":
            body.append(f"\tr.{f} = r.{f} * 3 + x")
        elif t == "float":
            body.append(f"\tr.{f} = r.{f} * 0.5 + float(x)")
        else:
            body.append(f"\tr.{f} = r.{f} + {vt}(float(x))")
            body.append(f"\tr.{f}.{r.choice(lanes)} = r.{f}.{lanes[0]} * 2.0")
    src += ["fn bump(r: Rec, x: int) -> Rec {"] + body + ["\treturn r", "}"]
    show = []
    for f, t in fields:
        if t in VECS:
            show.append(f"{{r.{f}.{lanes[0]}}} {{r.{f}.{lanes[-1]}}}")
        else:
            show.append(f"{{r.{f}}}")
    src += ["fn show(r: Rec) -> str {", '\treturn $"' + " ".join(show) + '"', "}"]
    src += ["fn total(rs: [Rec]) -> long {", "\tvar t: long = 0", "\tfor r in rs {"]
    for f, t in fields:
        if t in SIZED or t == "int":
            src.append(f"\t\tt += long(r.{f})")
    src += ["\t}", "\treturn t", "}"]
    src += ["fn grow(xs: [u32], ys: [i16]) {", "\tfor i in 0..len(xs) {",
            f"\t\txs[i] = xs[i] * {r.choice([2, 3, 65537, 70000])} % 4294967296" if r.random() < 0.8 else "\t\txs[i] = xs[i] * 65537",
            f"\t\tys[i % len(ys)] = (ys[i % len(ys)] + {r.randint(1, 9000)}) % 32768", "\t}", "}"]
    def init(t):
        if t in SIZED:
            lo, hi = SIZED[t]
            return str(r.choice([lo, hi, r.randint(lo, hi), 0]))
        if t == "int":
            return str(r.randint(-100, 100))
        if t == "float":
            return r.choice(["0.5", "-2.0", "100.25"])
        return f"{vt}({r.choice(['1.0', '0.0', '-3.5'])})"
    lit = f"{name}.Rec {{ " + ", ".join(f"{f}: {init(t)}" for f, t in fields) + " }"
    m = r.randint(1, 12)
    main = [f"let ln = {m}",
            "let lo: [u32] = array(ln, 0)",
            "let lf: [float] = array(ln, 0.0)",
            "for i in 0..ln {",
            f"\t{name}.kern(uvec3(i, 0, 0), {name}.P {{ n: ln, k: {r.randint(0, 99999)}, s: {r.choice(['1.5', '0.25', '-7.0'])} }}, lo, lf)",
            "}",
            "print(join(map(lo, x => str(x)), \",\"))",
            "print(join(map(lf, x => str(x)), \",\"))",
            f"var lr = {lit}",
            f"for i in 0..{r.randint(1, 6)} {{",
            f"\tlr = {name}.bump(lr, i * {r.randint(1, 50)})",
            f"\tprint({name}.show(lr))",
            "}",
            f"let lrs: [{name}.Rec] = [lr, {name}.bump(lr, {r.randint(0, 9)}), {lit}]",
            f"print({name}.total(lrs))",
            f"let lu: [u32] = [{r.randint(0, 4294967295)}, {r.randint(0, 99)}, 4294967295]",
            f"let li: [i16] = [{r.randint(-32768, 32767)}, -1]",
            f"{name}.grow(lu, li)",
            "print(join(map(lu, x => str(x)), \",\"))",
            "print(join(map(li, x => str(x)), \",\"))",
            "print(sum(lu) + long(lu[0]) + long(lu[0]))"]
    return "\n".join(src) + "\n", main


def walk_world(vt, kt, K):
    """What walk_stmt's lines call, in Python."""
    class V:
        def __init__(self, n, s):
            self.n, self.s = n, s

    def text(i):
        return f"value {i}"
    key = {"str": lambda i: f"key {i}", "int": lambda i: i*7919-100}
    ident = {"str": lambda k: int(k.split(" ")[1]), "int": lambda k: (k+100)//7919}
    num = {"int": lambda v: v, "str": lambda v: len(v)*7+int(v.split(" ")[1]) % 1000, "arr": lambda v: len(v)*7+v[0]+v[-1], "rec": lambda v: v.n+len(v.s)}[vt]
    new = {"int": lambda i: i, "str": text, "arr": lambda i: [i, 2], "rec": lambda i: V(i, text(i))}[vt]

    def total(m):
        s = len(m)
        for k, v in m.items():
            s = (s*31+ident[kt](k)*7+num(v)) % 1000003
        return s
    return {"walk_text": text, "WalkV": V, "walk_key_"+kt: key[kt], "walk_num_"+vt: num, "walk_new_"+K: new, "walk_sum_"+K: total, "WalkB_"+K: type("B", (), {"__init__": lambda s, m, o: s.__dict__.update(m=m, o=o)}),
            "walk_fill_"+K: lambda n, back: {key[kt](j): new(j) for j in (range(n-1, -1, -1) if back else range(n))}, "keys": list, "has": lambda m, k: k in m, "remove": lambda m, k: m.pop(k, None), "copy": dict,
            "push": lambda a, x: a.append(x), "map": lambda a, f: [f(x) for x in a], "true": True, "false": False}


def named_write(lines, py, ind):
    """The same lines as Fledge or as Python: a line is a text or (head, head in Python, lines); ⟦x≔1⟧ is the body of a
    struct literal; `#py ` and `#fl ` start a line for one of the two."""
    out = []
    for l in lines:
        if isinstance(l, tuple):
            out += ["\t"*ind+l[1 if py else 0]]+named_write(l[2], py, ind+1)+([] if py else ["\t"*ind+"}"])
            continue
        if l[:4] in ("#py ", "#fl "):
            if py == (l[:4] == "#py "):
                out.append("\t"*ind+l[4:])
            continue
        if py:
            l = re.sub(r"^(let|var) (\w+)(: [^=]*)? =", r"\2 =", l).replace("⟦", "(").replace("⟧", ")").replace("≔", "=")
            l = re.sub(r"(\w+) => ", r"lambda \1: ", re.sub(r"\[(\d*)\.\.(\d*)\]", r"[\1:\2]", l))
        else:
            l = l.replace("⟦", "{ ").replace("⟧", " }").replace("≔", ": ")
        out.append("\t"*ind+l)
    return out


def call_world(w):
    """What called_stmt's lines call, in Python."""
    R, text, big = w["NamedRec"], w["hold_text"], w["hold_big"]

    def call_r(i):
        return R(n=i, s=text(i), xs=big(i, 2), kids=[big(i+2, 2), big(i+4, 2)])

    def call_g(i):
        return R(s=i, items=big(i, 3), other=big(i+1, 2), rows=[big(i, 2), big(i+3, 2), big(i+5, 2)], rec=call_r(i), focus=call_r(i+7), recs=[call_r(1), call_r(2), call_r(3)], m={0: big(1, 2), 1: big(2, 2)}, q=[], opt=None, name=text(i))

    def call_add(g, n):
        g.s = (g.s*31+n) % 1000003

    def call_act(x, g, f):
        if x[0] == "a":
            g.items = big(f+x[1], 3)
        else:
            g.rec = call_r(f+x[1])
            g.other = g.rec.xs

    def rsum(r):
        return r.n+w["hold_sum"]([r.s])*3+w["hold_sum"](r.xs)*5+w["hold_sums"](r.kids)*7

    def call_sum(g):
        a, b = w["hold_sum"], w["hold_sums"]
        t = g.s+a(g.items)*3+a(g.other)*5+b(g.rows)*7+rsum(g.rec)*11+rsum(g.focus)*13+a(g.m[0])*17+a(g.m[1])*19+b(g.q)*23+a([g.name])*29
        for r in g.recs:
            t = t*3+rsum(r)
        return (t+(a(g.opt)*31 if g.opt is not None else 0)) % 1000000007
    return {"CallR": R, "call_r": call_r, "call_g": call_g, "call_add": call_add, "call_rsum": rsum, "call_sum": call_sum, "call_put": lambda g, v: setattr(g, "items", v), "call_same": lambda v: v, "g_repeat": lambda n, x: [x]*n, "call_len": lambda v: len(v)+len(v[0]), "CallA": lambda n: ("a", n), "CallB": lambda n: ("b", n), "call_act": call_act,
            "map": lambda a, f: [f(x) for x in a], "remove": lambda a, i: a.pop(i)}


def named_world():
    """What named_stmt's lines call, in Python."""
    class NamedRec:
        def __init__(self, **k):
            self.__dict__.update(k)

    def text(i):
        return f"text number {i} that is long enough"

    def total(b):
        return sum(int(x.split()[2])*(j % 97+1) for j, x in enumerate(b))

    def totals(b):
        return sum(total(x)*(j+1) for j, x in enumerate(b))

    def big(i, n):
        return [text(i+j) for j in range(n)]
    w = {"hold_text": text, "hold_big": big, "hold_sum": total, "hold_sums": totals, "NamedRec": NamedRec, "NamedTop": NamedRec, "long": int,
         "push": lambda a, x: a.append(x), "pop": lambda a: a.pop(), "insert": lambda a, i, x: a.insert(i, x), "join": lambda a, x: x.join(a), "named_look": lambda b: len(b)+len(b[0]),
         "named_two": lambda i: [big(i, 3), big(i+1, 2)], "named_map": lambda i: {0: big(i, 2), 1: big(i+5, 2)}}
    w["named_rec"] = lambda i: NamedRec(n=i, s=text(i), xs=big(i, 2), kids=[big(i+1, 2), big(i+2, 3)], m={0: big(i+3, 2), 1: big(i+4, 2)})
    w["named_sum"] = lambda r: r.n+total([r.s])*3+total(r.xs)*5+totals(r.kids)*7+total(r.m[0])*11+total(r.m[1])*13
    return w


class HoldList(list):
    """A list with a second one beside it, for lines_stmt."""


class Gen:
    def __init__(self, seed, modules=True):
        self.r = random.Random(seed)
        self.modules = modules
        self.n = 0
        self.scopes = []
        self.structs = {}  # name -> [(field, type)]
        self.mutable = set()  # structs whose fields statements may change
        self.enums = {}  # name -> [(variant, [types])]
        self.kinds = {}  # enums without values: name -> [variants]
        self.funcs = []  # dicts: name, params [(n, t)], ret, idx
        self.cur = None  # index of the function being made
        self.lines = []
        self.ind = 0
        self.loops = 0
        self.frozen = set()  # element types of arrays an enclosing `for x in a` walks: no push/insert then
        self.hoist = []  # statements an expression needs before the statement that uses it
        self.lam = 0  # >0 inside an inline function: nothing can be hoisted
        self.uses = set()
        self.ret = None
        self.strict = False  # in a `checked` block: no sums of a `parallel for` there
        self.chan_ok = True

    # ---- small helpers
    def name(self, p="v"):
        self.n += 1
        return f"{p}{self.n}"

    def emit(self, s):
        self.lines.append("\t" * self.ind + s)

    def chance(self, p):
        return self.r.random() < p

    def pick(self, xs):
        return self.r.choice(xs)

    def vars(self, pred):
        seen, out = set(), []
        for sc in reversed(self.scopes):
            for v in reversed(sc):
                if v["n"] in seen:
                    continue
                seen.add(v["n"])
                if pred(v):
                    out.append(v)
        return out

    def declare(self, n, t, mut):
        self.scopes[-1].append({"n": n, "t": t, "mut": mut})

    def var_of(self, t, mut=False):
        vs = self.vars(lambda v: v["t"] == t and (v["mut"] or not mut))
        return self.pick(vs)["n"] if vs else None

    def fresh_block(self):
        self.scopes.append([])

    # ---- types
    def scalar_type(self):
        return self.pick([INT, INT, INT, LONG, U64, F64, F64, F32, BOOL, STR, STR, STR])

    def any_type(self):
        x = self.r.random()
        if x < 0.5:
            return self.scalar_type()
        if x < 0.72:
            el = [INT, INT, STR, F64, LONG, BOOL] + [("struct", s) for s in self.structs]
            return arr(self.pick(el))
        if x < 0.8:
            return ("struct", self.pick(list(self.structs)))
        if x < 0.86:
            return ("enum", self.pick(list(self.enums)))
        if x < 0.89:
            return ("kind", self.pick(list(self.kinds)))
        if x < 0.95:
            return mp(self.pick([STR, INT, LONG]), self.pick([INT, STR, F64]))
        return opt(self.pick([INT, STR, F64]))

    # ---- literals
    def int_lit(self):
        x = self.r.random()
        if x < 0.7:
            v = self.r.randint(0, 20)
        elif x < 0.92:
            v = self.r.randint(-1000, 1000)
        else:
            v = self.pick([2147483647, -2147483647, 65535, 255, 256, 1 << 20, 46341, -46341, 1000000, -128, 127])
        return f"({v})" if v < 0 else str(v)

    def long_lit(self):
        x = self.r.random()
        if x < 0.5:
            v = self.r.randint(-100, 100)
        elif x < 0.8:
            v = self.r.randint(-(1 << 40), 1 << 40)
        else:
            v = self.pick([9223372036854775807, -9223372036854775807, 4294967296, 4294967295, 2147483648, 3037000499, -2147483649])
        if -(1 << 31) < v < (1 << 31):
            return f"long({v})"
        return f"({v})" if v < 0 else str(v)

    def u64_lit(self):
        v = self.pick([0, 1, 2, 7, 255, 1 << 32, 1 << 63, (1 << 64) - 1, self.r.randint(0, (1 << 64) - 1), self.r.randint(0, 1000)])
        if v < (1 << 31):
            return f"u64({v})"
        if v < (1 << 63):
            return f"u64({v})"
        return f"u64({v - (1 << 64)})" if self.chance(0.5) else f"(u64(0) - u64({(1 << 64) - v}))"

    def f64_lit(self):
        v = self.pick(F64S)
        return f"({v})" if v.startswith("-") else v

    def lit(self, t):
        if t == INT:
            return self.int_lit()
        if t == LONG:
            return self.long_lit()
        if t == U64:
            return self.u64_lit()
        if t == F64:
            return self.f64_lit()
        if t == F32:
            v = self.pick(F32S)
            return f"f32({v})" if self.chance(0.5) else f"f32(({v}))"
        if t == BOOL:
            return self.pick(["true", "false"])
        if t == STR:
            return q(self.pick(STRS))
        return self.expr(t, 5)

    # ---- expressions
    def expr(self, t, d=0):
        if isinstance(t, str):
            return self.scalar(t, d)
        k = t[0]
        if k == "arr":
            return self.array(t[1], d)
        if k == "map":
            return self.map_e(t, d)
        if k == "struct":
            return self.struct_e(t[1], d)
        if k == "enum":
            return self.enum_e(t[1], d)
        if k == "kind":
            v = self.var_of(t)
            if v and self.chance(0.5):
                return v
            return t[1] + "." + self.pick(self.kinds[t[1]])
        if k == "opt":
            return self.opt_e(t, d)
        if k == "fn":
            return self.lambda_e(t, d)
        raise ValueError(t)

    def leaf(self, t):
        v = self.var_of(t)
        if v and self.chance(0.75):
            return v
        return self.lit(t)

    def scalar(self, t, d):
        if d >= 4 or self.chance(0.2 + 0.17 * d):
            return self.leaf(t)
        f = {INT: self.int_e, LONG: self.long_e, U64: self.u64_e, F64: self.f64_e, F32: self.f32_e, BOOL: self.bool_e, STR: self.str_e}[t]
        e = f(d + 1)
        # spec/numbers.md: ints that wrap, longs that stop
        if t in (INT, LONG, U64) and self.chance(0.05):
            e = f"{self.pick(['unchecked', 'unchecked', 'checked'])}({e})"
        return e

    def idx(self, n, d):
        """An index into something of length n, usually in range."""
        e = self.expr(INT, d + 1)
        if self.chance(0.02):
            return self.unknown(e)
        return f"(({e}) % max({n}, 1) + max({n}, 1)) % max({n}, 1)"

    def unknown(self, e):
        """The compiler refuses an index that is always out of range (FDG0030). Where only constants decide, the value
        comes from a call, which it does not look into: then the program stops when it runs. Variables stay as they are."""
        names = set(re.findall(r"[A-Za-z_]\w*", re.sub(r'"(\\.|[^"\\])*"', "", e)))
        return e if any(v["n"] in names and not v["n"].startswith("C") for s in self.scopes for v in s) else f"g_int({e})"

    def divisor(self, e, one):
        return e if self.chance(0.04) else f"({e} | {one})"

    def int_e(self, d):
        c = self.r.randint(0, 34)
        e = lambda: self.expr(INT, d)
        if c <= 5:
            return f"({e()} {self.pick(['+', '-', '*', '+', '-'])} {e()})"
        if c == 6:
            return f"({e()} / {self.divisor(e(), '1')})"
        if c == 7:
            return f"({e()} % {self.divisor(e(), '1')})"
        if c == 8:
            return f"({e()} {self.pick(['&', '|', '^'])} {e()})"
        if c == 9:
            return f"({e()} {self.pick(['<<', '>>'])} {e() if self.chance(0.5) else self.r.randint(0, 40)})"
        if c == 10:
            return f"(-{e()})" if self.chance(0.5) else f"(~{e()})"
        if c == 11:
            return f"len({self.expr(self.pick([STR, arr(INT), arr(STR)]), d)})"
        if c == 12:
            a = self.arr_ref(INT, d)
            if self.chance(0.6):
                return f"g_at({a}, {self.expr(INT, d + 1)}, {self.leaf(INT)})"
            return f"{a}[{self.idx('len(' + a + ')', d)}]"
        if c == 13:
            s = self.expr(STR, d)
            return f"({s} + \"z\")[{self.idx('len(' + s + ') + 1', d)}]"
        if c == 14:
            return f"{self.pick(['min', 'max'])}({e()}, {e()})"
        if c == 15:
            return f"abs({e()})"
        if c == 16:
            src = self.pick([LONG, F64, F32, U64])
            inner = self.expr(src, d)
            if src == LONG and self.chance(0.8):
                inner = f"({inner} % long(1000000))"
            if src == U64 and self.chance(0.8):
                inner = f"({inner} % u64(1000000))"
            return f"int({inner})"
        if c == 17:
            return f"find({self.expr(STR, d)}, {self.expr(STR, d)})"
        if c == 18:
            return f"count({self.expr(arr(INT), d)}, {self.lam1(INT, BOOL, d)})"
        if c == 19:
            return self.call(INT, d) or e()
        if c == 20:
            return f"({self.expr(opt(INT), d)} ?? {e()})"
        if c == 21:
            return self.match_value(INT, d) or e()
        if c == 22:
            return self.field(INT, d) or e()
        if c == 23:
            return f"({self.err_call(INT, d)} ?? {e()})"
        if c == 24:
            return "'" + self.pick(list("az09 _~AZ")) + "'"
        if c == 25:
            return self.fnval_call(INT, d) or e()
        if c == 26:
            return f"{self.pick(['min', 'max'])}({self.nonempty(INT, d)})"
        if c == 27:
            return self.enum_value(INT, d) or e()
        if c == 28:
            return f"len(split({self.expr(STR, d)}, {q(self.pick(SEPS))}))"
        if c == 29:
            return self.generic(INT, d) or e()
        if c == 30:
            return f"int({q(self.pick(['12', '-7', ' 42 ', '2147483647', '0']))})"
        if c == 31:
            return f"find({self.arr_ref(INT, d)}, {e()})"
        if c == 32 and self.modules:
            return self.module_int(d)
        if c == 33:
            return f"int({self.expr(F64, d)})"
        return self.leaf(INT)

    def nonempty(self, t, d):
        return "[" + ", ".join(self.expr(t, d + 1) for _ in range(self.r.randint(1, 3))) + "]"

    def long_e(self, d):
        c = self.r.randint(0, 17)
        e = lambda: self.expr(LONG, d)
        if c <= 4:
            return f"({e()} {self.pick(['+', '-', '*'])} {e()})"
        if c == 5:
            return f"({e()} / {self.divisor(e(), 'long(1)')})"
        if c == 6:
            return f"({e()} % {self.divisor(e(), 'long(1)')})"
        if c == 7:
            return f"({e()} {self.pick(['&', '|', '^', '<<', '>>'])} {e() if self.chance(0.5) else self.int_lit()})"
        if c == 8:
            return f"long({self.expr(self.pick([INT, U64, F64, F32]), d)})"
        if c == 9:
            return f"sum({self.expr(arr(INT), d)})"
        if c == 10:
            return f"hash({self.expr(self.pick([INT, LONG, STR, U64]), d)})"
        if c == 11:
            return f"({self.expr(INT, d)} * {e()})"
        if c == 12:
            return f"sum({self.expr(arr(INT), d)}, {self.lam1(INT, INT, d)})"
        if c == 13:
            return self.call(LONG, d) or e()
        if c == 14:
            return f"(-{e()})"
        if c == 15:
            return f"{self.pick(['min', 'max'])}({e()}, {e()})"
        if c == 16:
            return f"(long({self.expr(INT, d)}) + {self.expr(INT, d)})"
        return self.leaf(LONG)

    def u64_e(self, d):
        c = self.r.randint(0, 9)
        e = lambda: self.expr(U64, d)
        if c <= 3:
            return f"({e()} {self.pick(['+', '-', '*', '&', '|', '^'])} {e()})"
        if c == 4:
            return f"({e()} {self.pick(['/', '%'])} {self.divisor(e(), 'u64(1)')})"
        if c == 5:
            return f"({e()} {self.pick(['<<', '>>'])} {self.int_lit()})"
        if c == 6:
            return f"u64({self.expr(LONG, d)})"
        if c == 7:
            return f"(~{e()})"
        if c == 8:
            return f"{self.pick(['min', 'max'])}({e()}, {e()})"
        return self.leaf(U64)

    def f64_e(self, d):
        c = self.r.randint(0, 19)
        e = lambda: self.expr(F64, d)
        if c <= 5:
            return f"({e()} {self.pick(['+', '-', '*', '/'])} {e()})"
        if c == 6:
            return f"f64({self.expr(self.pick([INT, LONG, F32, U64]), d)})"
        if c == 7:
            return f"sqrt({e()})"
        if c == 8:
            return f"floor({e()})"
        if c == 9:
            return f"abs({e()})"
        if c == 10:
            return f"{self.pick(['min', 'max'])}({e()}, {e()})"
        if c == 11:
            return f"(-{e()})"
        if c == 12:
            a = self.arr_ref(F64, d)
            if self.chance(0.6):
                return f"g_at({a}, {self.expr(INT, d + 1)}, {self.leaf(F64)})"
            return f"{a}[{self.idx('len(' + a + ')', d)}]"
        if c == 13:
            return f"sum({self.expr(arr(F64), d)})"
        if c == 14:
            return self.call(F64, d) or e()
        if c == 15:
            return self.field(F64, d) or e()
        if c == 16:
            return f"f64({q(self.pick(['1.5', '-2e3', ' 7 ', '0.1', '-0', '1e308']))})"
        if c == 17 and self.modules:
            self.uses.add("math")
            f = self.pick(["sin", "cos", "exp", "atan", "round", "ceil", "trunc", "log2", "tan", "log", "log10"])
            return f"math.{f}({e()})"
        if c == 18:
            return f"({e()} * {e()} + {e()})"
        return self.leaf(F64)

    def f32_e(self, d):
        c = self.r.randint(0, 10)
        e = lambda: self.expr(F32, d)
        if c <= 4:
            return f"({e()} {self.pick(['+', '-', '*', '/'])} {e()})"
        if c == 5:
            src = self.pick([INT, F64, LONG])
            return f"f32(f64({self.expr(src, d)}))" if src == F64 else f"f32({self.expr(src, d)})"
        if c == 6:
            return f"sqrt({e()})"
        if c == 7:
            return f"abs({e()})"
        if c == 8:
            return f"floor({e()})"
        if c == 9:
            return f"{self.pick(['min', 'max'])}({e()}, {e()})"
        return self.leaf(F32)

    def bool_e(self, d):
        c = self.r.randint(0, 17)
        if c <= 4:
            t = self.pick([INT, INT, LONG, U64, F64, F32, STR])
            op = self.pick(["==", "!=", "<", "<=", ">", ">="])
            return f"({self.expr(t, d)} {op} {self.expr(t, d)})"
        if c == 5:
            return f"({self.expr(BOOL, d)} {self.pick(['&&', '||'])} {self.expr(BOOL, d)})"
        if c == 6:
            return f"(!{self.expr(BOOL, d)})"
        if c == 7:
            return f"contains({self.expr(STR, d)}, {self.expr(STR, d)})"
        if c == 8:
            t = self.pick([INT, STR])
            return f"contains({self.expr(arr(t), d)}, {self.expr(t, d)})"
        if c == 9:
            m = self.vars(lambda v: isinstance(v["t"], tuple) and v["t"][0] == "map")
            if m:
                v = self.pick(m)
                return f"has({v['n']}, {self.expr(v['t'][1], d)})"
        if c == 10:
            return f"{self.pick(['starts_with', 'ends_with'])}({self.expr(STR, d)}, {self.expr(STR, d)})"
        if c == 11:
            return f"{self.pick(['is_int', 'is_long', 'is_f64'])}({self.expr(STR, d)})"
        if c == 12:
            return f"{self.pick(['any', 'all'])}({self.expr(arr(INT), d)}, {self.lam1(INT, BOOL, d)})"
        if c == 13:
            return f"({self.expr(opt(INT), d)} {self.pick(['==', '!='])} none)"
        if c == 14 and self.kinds:
            k = ("kind", self.pick(list(self.kinds)))
            return f"({self.expr(k, d)} {self.pick(['==', '!='])} {self.expr(k, d)})"
        if c == 15:
            return self.call(BOOL, d) or self.leaf(BOOL)
        if c == 16:
            return f"({self.expr(F64, d)} != {self.expr(F64, d)})"
        return self.leaf(BOOL)

    def str_e(self, d):
        c = self.r.randint(0, 25)
        e = lambda: self.expr(STR, d)
        if c <= 2:
            return f"({e()} + {e()})"
        if c <= 5:
            return self.interp(d)
        if c == 6:
            return f"str({self.expr(self.pick([INT, LONG, U64, F64, F32, BOOL]), d)})"
        if c == 7:
            s = e()
            a = self.r.randint(0, 4)
            if self.chance(0.5):
                return f"{s}[min({a}, len({s}))..]"
            return f"{s}[..min({a}, len({s}))]"
        if c == 8:
            return f"{self.pick(['upper', 'lower', 'trim'])}({e()})"
        if c == 9:
            return f"replace({e()}, {q(self.pick(['a', 'b', ',', 'l', '😀', 'ab']))}, {e()})"
        if c == 10:
            return f"join({self.expr(arr(STR), d)}, {q(self.pick([',', '', ' - ']))})"
        if c == 11:
            return f"chr(97 + (({self.expr(INT, d)}) % 26 + 26) % 26)"
        if c == 12:
            a = self.arr_ref(STR, d)
            if self.chance(0.6):
                return f"g_at({a}, {self.expr(INT, d + 1)}, {self.leaf(STR)})"
            return f"{a}[{self.idx('len(' + a + ')', d)}]"
        if c == 13:
            return self.call(STR, d) or e()
        if c == 14:
            return self.field(STR, d) or e()
        if c == 15:
            return f"({self.expr(opt(STR), d)} ?? {e()})"
        if c == 16:
            return f"({self.err_call(STR, d)} ?? {e()})"
        if c == 17 and self.kinds:
            return f"str({self.expr(('kind', self.pick(list(self.kinds))), d)})"
        if c == 18:
            return self.enum_value(STR, d) or e()
        if c == 19:
            return f"join(map({self.expr(arr(INT), d)}, {self.lam1(INT, STR, d)}), \",\")"
        if c == 20:
            return self.fnval_call(STR, d) or e()
        if c == 21:
            return "@" + q(self.pick(["C:\\dir", 'a""b', "\\d+", "x{y}", "multi\nline"]))
        if c == 22:
            return self.generic(STR, d) or e()
        if c == 23 and self.modules:
            return self.module_str(d)
        if c == 24:
            return self.match_value(STR, d) or e()
        return self.leaf(STR)

    def interp(self, d):
        parts = []
        for _ in range(self.r.randint(1, 3)):
            txt = self.pick(["", "a=", " ", "x:", "{{", "}}", "é", ", "])
            t = self.pick([INT, LONG, F64, F32, BOOL, STR, U64])
            ex = self.expr(t, d + 1)
            if '"' in ex:
                ex = self.leaf(t)
            if '"' in ex:
                ex = "str(" + self.int_lit() + ")"
            parts.append(txt + "{" + ex + "}")
        return self.pick(["$", "$", "$", "$@"]) + '"' + "".join(parts) + self.pick(["", "!", "}}"]) + '"'

    def arr_ref(self, t, d):
        v = self.vars(lambda v: v["t"] == arr(t))
        if v and self.chance(0.7):
            return self.pick(v)["n"]
        return self.nonempty(t, d)

    def array(self, t, d):
        c = self.r.randint(0, 11)
        if d >= 4 or c <= 2:
            v = self.var_of(arr(t))
            if v and self.chance(0.6):
                return v
            return self.nonempty(t, d)
        if c == 3:
            src = self.pick([INT, STR, F64])
            return f"map({self.expr(arr(src), d + 1)}, {self.lam1(src, t, d + 1)})"
        if c == 4:
            return f"filter({self.expr(arr(t), d + 1)}, {self.lam1(t, BOOL, d + 1)})"
        if c == 5 and t == INT:
            return f"range({self.r.randint(-3, 3)}, {self.r.randint(0, 8)})"
        if c == 6:
            return f"copy({self.expr(arr(t), d + 1)})"
        if c == 7:
            a = self.expr(arr(t), d + 1)
            return f"{a}[min({self.r.randint(0, 3)}, len({a}))..]"
        if c == 8 and t == STR:
            return f"split({self.expr(STR, d + 1)}, {q(self.pick(SEPS))})"
        if c == 9 and t in (INT, STR):
            return f"unique({self.expr(arr(t), d + 1)})"
        if c == 10:
            fill = f"g_repeat[{tn(t)}]" if isinstance(t, tuple) else "array"
            return f"{fill}({self.r.randint(0, 4)}, {self.expr(t, d + 1)})"
        if c == 11 and t in (INT, STR, LONG):
            ms = self.vars(lambda v: isinstance(v["t"], tuple) and v["t"][0] == "map" and v["t"][1] == t)
            if ms:
                return f"keys({self.pick(ms)['n']})"
        return self.nonempty(t, d)

    def map_e(self, t, d):
        v = self.var_of(t)
        if v and self.chance(0.5):
            return v
        items = [f"{self.expr(t[1], d + 2)}: {self.expr(t[2], d + 2)}" for _ in range(self.r.randint(1, 3))]
        return "{" + ", ".join(items) + "}"

    def struct_e(self, s, d):
        v = self.var_of(("struct", s))
        if v and (self.chance(0.5) or d > 3):
            return v
        if self.chance(0.15) and d < 3:
            c = self.call(("struct", s), d)
            if c:
                return c
        fs = ", ".join(f"{f}: {self.expr(ft, d + 2)}" for f, ft in self.structs[s])
        return f"{s} {{ {fs} }}"

    def enum_e(self, en, d):
        v = self.var_of(("enum", en))
        if v and (self.chance(0.4) or d > 3):
            return v
        var, ts = self.pick(self.enums[en])
        if not ts:
            return f"{en}.{var}" if self.chance(0.3) else var
        return f"{var}(" + ", ".join(self.expr(t, d + 2) for t in ts) + ")"

    def opt_e(self, t, d):
        v = self.var_of(t)
        if v and self.chance(0.5):
            return v
        c = self.r.randint(0, 3)
        if c <= 1:
            e = self.call(t, d)
            if e:
                return e
        if c == 2 and t[1] in (INT, STR, F64):
            return f"g_first[{tn(t[1])}]([])"
        return f"g_first({self.nonempty(t[1], d)})"

    def lam1(self, xt, rt, d):
        x = self.name("x")
        return x + " => " + self.in_lambda(x, xt, rt, d)

    def in_lambda(self, x, xt, rt, d):
        self.lam += 1
        self.scopes.append([{"n": x, "t": xt, "mut": False}])
        e = self.expr(rt, d + 1)
        self.scopes.pop()
        self.lam -= 1
        return e

    def lambda_e(self, t, d):
        ps, rt = t[1], t[2]
        names = [self.name("a") for _ in ps]
        self.lam += 1
        self.scopes.append([{"n": n, "t": pt, "mut": False} for n, pt in zip(names, ps)])
        e = self.expr(rt, d + 1)
        self.scopes.pop()
        self.lam -= 1
        head = names[0] if len(names) == 1 else "(" + ", ".join(names) + ")"
        return f"{head} => {e}"

    def fnval_call(self, rt, d):
        vs = self.vars(lambda v: isinstance(v["t"], tuple) and v["t"][0] == "fn" and v["t"][2] == rt)
        if not vs or d > 3:
            return None
        v = self.pick(vs)
        return f"{v['n']}(" + ", ".join(self.expr(a, d + 1) for a in v["t"][1]) + ")"

    def callable(self, rt):
        return [f for f in self.funcs if f["ret"] == rt and (self.cur is None or f["idx"] < self.cur)]

    def args(self, f, d):
        return ", ".join(self.expr(t, d + 1) for _, t in f["params"])

    def call(self, rt, d):
        fs = self.callable(rt)
        if not fs or d > 3:
            return None
        f = self.pick(fs)
        if f["name"] == "rec":
            # deep recursion is FDG1009, or an endless loop in release builds (SPEC.md): keep it shallow
            return f"rec(({self.expr(INT, d + 1)}) % 40, {self.expr(LONG, d + 1)})"
        return f"{f['name']}({self.args(f, d)})"

    def err_call(self, t, d):
        fs = self.callable(res(t))
        if not fs or d > 3 or self.chance(0.2):
            return f"g_check({self.expr(BOOL, d + 1)}, {self.expr(t, d + 1)})"
        f = self.pick(fs)
        if f["name"] == "rec":
            # deep recursion is FDG1009, or an endless loop in release builds (SPEC.md): keep it shallow
            return f"rec(({self.expr(INT, d + 1)}) % 40, {self.expr(LONG, d + 1)})"
        return f"{f['name']}({self.args(f, d)})"

    def generic(self, t, d):
        if d > 3:
            return None
        c = self.r.randint(0, 4)
        if c == 0:
            return f"g_last({self.nonempty(t, d)}, {self.expr(t, d + 1)})"
        if c == 1:
            return f"g_pick({self.expr(BOOL, d + 1)}, {self.expr(t, d + 1)}, {self.expr(t, d + 1)})"
        if c == 2:
            return f"g_top({self.nonempty(t, d)})"
        if c == 3:
            return f"(g_first({self.nonempty(t, d)}) ?? {self.expr(t, d + 1)})"
        return f"g_box({self.expr(t, d + 1)}).item"

    def field(self, t, d):
        cands = [(s, f) for s, fs in self.structs.items() for f, ft in fs if ft == t]
        if not cands:
            return None
        s, f = self.pick(cands)
        return f"{self.struct_e(s, d + 1)}.{f}"

    def match_value(self, rt, d):
        """`let m = match x { ... }`, hoisted before the statement."""
        if self.lam or d > 3:
            return None
        n = self.name("m")
        self.lam += 1
        if self.chance(0.5) or not self.enums:
            st = self.pick([INT, STR])
            x = self.expr(st, d + 1)
            arms, used = [], set()
            for _ in range(self.r.randint(1, 4)):
                v = self.lit(st) if st == STR else str(self.r.randint(-2, 6))
                if st == INT and self.chance(0.2):
                    v = "'a' | 'b'"
                if v in used:
                    continue
                used.add(v)
                arms.append(f"{v} => {self.expr(rt, d + 2)}")
            arms.append(f"_ => {self.expr(rt, d + 2)}")
        else:
            en = self.pick(list(self.enums))
            x = self.expr(("enum", en), d + 1)
            arms = []
            for var, ts in self.enums[en]:
                if ts:
                    ns = [self.name("p") for _ in ts]
                    self.scopes.append([{"n": a, "t": t, "mut": False} for a, t in zip(ns, ts)])
                    arms.append(f"{var}({', '.join(ns)}) => {self.expr(rt, d + 2)}")
                    self.scopes.pop()
                else:
                    arms.append(f"{var} => {self.expr(rt, d + 2)}")
            if self.chance(0.3):
                arms[-1] = arms[-1].split(" => ")[0] + " => " + self.expr(rt, d + 2)
        self.lam -= 1
        self.hoist.append([f"let {n} = match ({x}) {{"] + ["\t" + a for a in arms] + ["}"])
        self.declare_later = (n, rt)
        return n

    def enum_value(self, rt, d):
        return self.match_value(rt, d)

    # ---- module calls in expressions
    def module_int(self, d):
        c = self.r.randint(0, 3)
        s = self.expr(STR, d + 1)
        if c == 0:
            self.uses.add("unicode")
            return f"unicode.{self.pick(['len', 'width'])}({s})"
        if c == 1:
            self.uses.add("regex")
            return f"len(regex.find_all({q(self.pick(REGEXES))}, {s}))"
        if c == 2:
            self.uses.add("encoding")
            return f"encoding.from_u32_le({s} + \"abcd\", 0) > long(0) ? 1 : 0" if False else f"int(encoding.from_u32_le({s} + \"abcd\", 0) % long(1000))"
        self.uses.add("math")
        return f"math.clamp({self.expr(INT, d + 1)}, {self.r.randint(-5, 0)}, {self.r.randint(0, 9)})"

    def module_str(self, d):
        c = self.r.randint(0, 8)
        s = self.expr(STR, d + 1)
        if c == 0:
            self.uses.add("encoding")
            return f"encoding.{self.pick(['base64', 'hex', 'base64_url'])}({s})"
        if c == 1:
            self.uses.add("json")
            return f"json.quote({s})"
        if c == 2:
            self.uses.add("unicode")
            return f"unicode.{self.pick(['upper', 'lower', 'nfc'])}({s})"
        if c == 3:
            self.uses.add("url")
            return f"url.encode({s})"
        if c == 4:
            self.uses.add("html")
            return f"html.escape({s})"
        if c == 5:
            self.uses.add("regex")
            return f"regex.replace({q(self.pick(REGEXES))}, {s}, {q(self.pick(['<$1>', '', '-', '$$', '[$0]']))})"
        if c == 6:
            self.uses.add("crypto")
            return f"crypto.{self.pick(['sha256', 'blake2b'])}({s})"
        if c == 7:
            self.uses.add("encoding")
            return f"(encoding.from_hex({s}) ?? \"bad hex\")"
        self.uses.add("json")
        return f"json.write({self.pick([s, self.expr(arr(INT), d + 1), self.expr(arr(STR), d + 1), self.expr(F64, d + 1)])})"

    # ---- statements
    def expr_stmt(self, t, d=0):
        """An expression for a statement; emits what it hoisted first."""
        self.hoist = []
        self.declare_later = None
        e = self.expr(t, d)
        for h in self.hoist:
            for line in h:
                self.emit(line)
        return e

    def flush(self, e_fn):
        self.hoist = []
        e = e_fn()
        hs = self.hoist
        self.hoist = []
        for h in hs:
            for line in h:
                self.emit(line)
        return e

    def block(self, n, depth):
        self.fresh_block()
        self.ind += 1
        for _ in range(n):
            self.stmt(depth)
        self.ind -= 1
        self.scopes.pop()

    def printable_vars(self):
        return self.vars(lambda v: v["t"] in PRINTABLE)

    def stmt(self, depth):
        c = self.r.randint(0, 40)
        if depth >= 3 and c >= 20:
            c = self.r.randint(0, 19)
        if c <= 4:
            return self.decl()
        if c <= 7:
            return self.assign()
        if c <= 9:
            return self.print_stmt()
        if c == 10:
            return self.array_stmt()
        if c == 11:
            return self.map_stmt()
        if c == 12:
            return self.field_stmt()
        if c == 13:
            return self.call_stmt()
        if c == 14:
            return self.str_append()
        if c == 15:
            return self.loop_exit()
        if c == 16:
            return self.fn_decl()
        if c == 17:
            return self.sort_stmt()
        if c == 18:
            return self.early_return()
        if c == 19:
            return self.decl()
        if c <= 23:
            return self.if_stmt(depth)
        if c <= 26:
            return self.for_range(depth)
        if c <= 28:
            return self.for_each(depth)
        if c == 29:
            return self.while_stmt(depth)
        if c <= 31:
            return self.match_stmt(depth)
        if c <= 33:
            return self.iflet_stmt(depth)
        if c == 34:
            return self.parallel_stmt()
        if c == 35:
            return self.spawn_stmt()
        if c == 36:
            return self.keep_loop(depth)
        if c == 37 and self.modules:
            return self.module_stmt()
        if c == 39:
            return self.mode_block(depth)
        if c == 40:
            return self.wrapped_stmt()
        if c == 38:
            return self.pick([self.bytes_stmt, self.big_loop, self.channel_stmt, self.par_block, self.wide_stmt, self.errenum_stmt, self.short_stmt, self.round_stmt, self.round_stmt, self.handoff_stmt, self.handoff_stmt, self.lend_stmt, self.lend_stmt, self.table_stmt, self.shared_stmt, self.choice_stmt, self.keep_stmt, self.keep_stmt, self.grow_stmt, self.grow_stmt, self.parts_stmt, self.mixed_stmt, self.replace_stmt, self.replace_stmt, self.inner_stmt, self.move_stmt, self.move_stmt, self.texts_stmt, self.texts_stmt, self.nest_stmt, self.nest_stmt, self.many_stmt, self.many_stmt, self.edges_stmt, self.limits_stmt, self.fill_stmt, self.fill_stmt, self.hold_stmt, self.hold_stmt, self.walk_stmt, self.walk_stmt, self.lines_stmt, self.named_stmt, self.named_stmt, self.frame_stmt, self.called_stmt, self.called_stmt])()
        return self.decl()

    def decl(self, t=None):
        t = t or self.any_type()
        n = self.name()
        outer = [v["n"] for sc in self.scopes[1:-1] for v in sc if v["n"][0] == "v"]
        here = {v["n"] for v in self.scopes[-1]}
        if outer and self.chance(0.05) and not self.lam:
            m = self.pick(outer)
            if m not in here:
                n = m  # a name of an outer block, again in an inner one: may have another type
        mut = self.chance(0.6)
        e = self.flush(lambda: self.expr(t, 0))
        need_type = not isinstance(t, str) or t in (LONG, U64, F32) and self.chance(0.5)
        if isinstance(t, tuple) and t[0] == "arr" and self.chance(0.15):
            e = "[]"
        if isinstance(t, tuple) and t[0] == "map" and self.chance(0.1):
            e = "{}"
        ann = f": {tn(t)}" if need_type and (self.chance(0.6) or e in ("[]", "{}") or t[0] in ("opt", "fn")) else ""
        self.emit(f"{'var' if mut else 'let'} {n}{ann} = {e}")
        self.declare(n, t, mut)
        return n

    def assign(self):
        vs = self.vars(lambda v: v["mut"])
        if not vs:
            return self.decl()
        v = self.pick(vs)
        t = v["t"]
        if t in (INT, LONG, U64) and self.chance(0.15):
            self.emit(f"{v['n']}{self.pick(['++', '--'])}")
            return
        if t in (INT, LONG, U64) and self.chance(0.5):
            op = self.pick(["+=", "-=", "*=", "&=", "|=", "^=", "/=", "%=", "<<=", ">>="])
            rhs = self.flush(lambda: self.expr(t, 1))
            if op in ("/=", "%="):
                rhs = self.divisor(rhs, {INT: "1", LONG: "long(1)", U64: "u64(1)"}[t])
            if op in ("<<=", ">>="):
                rhs = str(self.r.randint(0, 33))
            if op == "*=" and t == INT and self.chance(0.7):
                self.emit(f"{v['n']} = {v['n']} % 10007")
            self.emit(f"{v['n']} {op} {rhs}")
            return
        if t in (F64, F32) and self.chance(0.5):
            rhs = self.flush(lambda: self.expr(t, 1))
            self.emit(f"{v['n']} {self.pick(['+=', '-=', '*=', '/='])} {rhs}")
            return
        rhs = self.flush(lambda: self.expr(t, 0))
        if t == STR and self.loops:
            rhs = f"g_cut({rhs})"  # a text that takes itself twice per round would grow without end
        self.emit(f"{v['n']} = {rhs}")

    def print_stmt(self):
        t = self.pick(PRINTABLE + [STR, STR])
        e = self.flush(lambda: self.expr(t, 0))
        self.emit(f"print({e})")

    def array_stmt(self):
        vs = self.vars(lambda v: isinstance(v["t"], tuple) and v["t"][0] == "arr")
        if not vs:
            return self.decl(arr(self.pick([INT, STR])))
        v = self.pick(vs)
        a, t = v["n"], v["t"][1]
        c = self.r.randint(0, 6)
        if t in self.frozen and c in (0, 2, 4):
            c = 1
        if c == 0:
            self.emit(f"push({a}, {self.flush(lambda: self.expr(t, 1))})")
        elif c == 1:
            i = self.flush(lambda: self.idx(f"len({a})", 1))
            e = self.flush(lambda: self.expr(t, 1))
            self.emit(f"if len({a}) > 0 {{")
            self.emit(f"\t{a}[{i}] = {e}")
            self.emit("}")
        elif c == 2:
            n = self.name("p")
            self.emit(f"if len({a}) > 0 {{")
            self.emit(f"\tlet {n} = pop({a})")
            if t in PRINTABLE:
                self.emit(f"\tprint({n})")
            self.emit("}")
        elif c == 3 and t in PRINTABLE and t not in (BOOL,):
            self.emit(f"print(join(map({a}, x => str(x)), \",\"))")
        elif c == 4:
            e = self.flush(lambda: self.expr(t, 1))
            self.emit(f"insert({a}, {self.r.randint(0, 2)} % (len({a}) + 1), {e})")
        elif c == 5 and t not in self.frozen:
            self.emit(f"if len({a}) > 1 {{")
            self.emit(f"\tlet {self.name('r')} = remove({a}, 1)")
            self.emit("}")
        else:
            self.emit(f"print(len({a}))")

    def map_stmt(self):
        vs = self.vars(lambda v: isinstance(v["t"], tuple) and v["t"][0] == "map")
        if not vs:
            return self.decl(mp(self.pick([STR, INT]), self.pick([INT, STR])))
        v = self.pick(vs)
        m, kt, vt = v["n"], v["t"][1], v["t"][2]
        c = self.r.randint(0, 5)
        k = self.flush(lambda: self.expr(kt, 2))
        if c <= 1:
            self.emit(f"{m}[{k}] = {self.flush(lambda: self.expr(vt, 1))}")
        elif c == 2:
            self.emit(f"remove({m}, {k})")
        elif c == 3 and vt in PRINTABLE:
            self.emit(f"print(get({m}, {k}, {self.flush(lambda: self.expr(vt, 2))}))")
        elif c == 4 and vt == INT:
            self.emit(f"if has({m}, {k}) {{")
            self.emit(f"\t{m}[{k}] += 1")
            self.emit("}")
        else:
            kk = self.name("k")
            self.emit(f"for {kk} in keys({m}) {{")
            self.emit(f"\tprint(str({kk}))" if kt != STR else f"\tprint({kk})")
            if vt in PRINTABLE:
                self.emit(f"\tprint({m}[{kk}])")
            self.emit("}")

    def field_stmt(self):
        vs = self.vars(lambda v: isinstance(v["t"], tuple) and v["t"][0] == "struct" and v["t"][1] in self.mutable)
        if not vs:
            return self.print_stmt()
        v = self.pick(vs)
        f, ft = self.pick(self.structs[v["t"][1]])
        if ft in (INT, LONG) and self.chance(0.1):
            self.emit(f"{v['n']}.{f}{self.pick(['++', '--'])}")
        elif ft in (INT, LONG, F64) and self.chance(0.4):
            self.emit(f"{v['n']}.{f} += {self.flush(lambda: self.expr(ft, 2))}")
        elif isinstance(ft, tuple) and ft[0] == "arr" and ft[1] not in self.frozen and self.chance(0.6):
            self.emit(f"push({v['n']}.{f}, {self.flush(lambda: self.expr(ft[1], 2))})")
        else:
            self.emit(f"{v['n']}.{f} = {self.flush(lambda: self.expr(ft, 1))}")

    def call_stmt(self):
        fs = [f for f in self.funcs if f["ret"] is None and (self.cur is None or f["idx"] < self.cur)]
        if not fs:
            return self.print_stmt()
        f = self.pick(fs)
        a = self.flush(lambda: self.args(f, 1))
        self.emit(f"{f['name']}({a})")

    def str_append(self):
        vs = self.vars(lambda v: v["mut"] and v["t"] == STR)
        if not vs:
            return self.decl(STR)
        v = self.pick(vs)["n"]
        e = self.flush(lambda: self.expr(STR, 1))
        if self.loops:
            self.emit(f"{v} = g_cut({v} + {e})")
        else:
            self.emit(f"{v} += {e}")

    def loop_exit(self):
        if not self.loops:
            return self.print_stmt()
        c = self.flush(lambda: self.expr(BOOL, 2))
        self.emit(f"if {c} {{")
        self.emit(f"\t{self.pick(['break', 'continue'])}")
        self.emit("}")

    def fn_decl(self):
        ps = [self.pick([INT, INT, STR, F64])]
        if self.chance(0.4):
            ps.append(self.pick([INT, STR]))
        rt = self.pick([INT, STR, F64, BOOL])
        n = self.name("fv")
        e = self.flush(lambda: self.lambda_e(fnt(ps, rt), 0))
        self.emit(f"let {n}: {tn(fnt(ps, rt))} = {e}")
        self.declare(n, fnt(ps, rt), False)

    def sort_stmt(self):
        vs = self.vars(lambda v: isinstance(v["t"], tuple) and v["t"][0] == "arr" and v["t"][1] not in self.frozen)
        if not vs:
            return self.print_stmt()
        v = self.pick(vs)
        t = v["t"][1]
        if t in (INT, LONG, F64, STR, U64, F32) and self.chance(0.5):
            self.emit(f"{self.pick(['sort', 'reverse'])}({v['n']})")
        elif t in (INT, STR) or (isinstance(t, tuple) and t[0] == "struct"):
            kt = self.pick([INT, STR])
            key = self.lam1(t, kt, 1)
            if self.chance(0.3):
                self.lam += 1
                a, b = self.name("x"), self.name("y")
                self.scopes.append([{"n": a, "t": t, "mut": False}, {"n": b, "t": t, "mut": False}])
                body = self.expr(BOOL, 2)
                self.scopes.pop()
                self.lam -= 1
                self.emit(f"sort_by({v['n']}, ({a}, {b}) => {body})")
            else:
                self.emit(f"sort_by({v['n']}, {key})")
        else:
            self.emit(f"reverse({v['n']})")
        if t in PRINTABLE and t != BOOL:
            self.emit(f"print(join(map({v['n']}, x => str(x)), \" \"))")

    def early_return(self):
        if self.ret is False or self.ret is None:
            return self.print_stmt()
        c = self.flush(lambda: self.expr(BOOL, 2))
        if self.ret == "void":
            self.emit(f"if {c} {{")
            self.emit("\treturn")
        else:
            rt = self.ret
            if rt[0] == "res" if isinstance(rt, tuple) else False:
                self.emit(f"if {c} {{")
                if self.chance(0.5):
                    self.emit(f"\tfail({self.flush(lambda: self.expr(STR, 2))})")
                    self.emit("}")
                    return
            else:
                self.emit(f"if {c} {{")
            want = rt[1] if isinstance(rt, tuple) and rt[0] == "res" else rt
            self.emit(f"\treturn {self.flush(lambda: self.expr(want, 1))}")
        self.emit("}")

    def if_stmt(self, depth):
        c = self.flush(lambda: self.expr(BOOL, 1))
        self.emit(f"if {c} {{")
        self.block(self.r.randint(1, 4), depth + 1)
        while self.chance(0.3):
            c = self.flush(lambda: self.expr(BOOL, 2))
            self.emit(f"}} else if {c} {{")
            self.block(self.r.randint(1, 3), depth + 1)
        if self.chance(0.5):
            self.emit("} else {")
            self.block(self.r.randint(1, 3), depth + 1)
        self.emit("}")

    def for_range(self, depth):
        i = self.name("i")
        a = self.r.randint(-2, 2)
        b = self.r.randint(0, 6) if depth < 2 else self.r.randint(0, 3)
        lo = str(a) if a >= 0 else f"({a})"
        hi = str(b)
        if self.chance(0.3):
            vs = self.vars(lambda v: v["t"] == arr(INT) or v["t"] == arr(STR))
            if vs:
                hi = f"min(len({self.pick(vs)['n']}), 6)"
        if self.chance(0.1):
            lo, hi = f"long({lo})", f"long({hi})"
        self.emit(f"for {i} in {lo}..{hi} {{")
        self.fresh_block()
        self.declare(i, LONG if lo.startswith("long") else INT, False)
        self.loops += 1
        self.block(self.r.randint(1, 5), depth + 1)
        self.loops -= 1
        self.scopes.pop()
        self.emit("}")

    def for_each(self, depth):
        vs = self.vars(lambda v: isinstance(v["t"], tuple) and v["t"][0] == "arr" or v["t"] == STR)
        if not vs:
            return self.for_range(depth)
        v = self.pick(vs)
        x = self.name("x")
        t = INT if v["t"] == STR else v["t"][1]
        self.emit(f"for {x} in {v['n']} {{")
        self.fresh_block()
        self.declare(x, t, False)
        self.loops += 1
        added = t not in self.frozen
        self.frozen.add(t)
        self.block(self.r.randint(1, 4), depth + 1)
        if added:
            self.frozen.discard(t)
        self.loops -= 1
        self.scopes.pop()
        self.emit("}")

    def while_stmt(self, depth):
        w = self.name("w")
        self.emit(f"var {w} = 0")
        c = self.flush(lambda: self.expr(BOOL, 2))
        self.emit(f"while {w} < {self.r.randint(0, 6)} && {c} {{")
        self.emit(f"\t{w} += 1")
        self.loops += 1
        self.block(self.r.randint(1, 4), depth + 1)
        self.loops -= 1
        self.emit("}")

    def bytes_stmt(self):
        """Compact arrays: [u8], [i16], [u32] check the range of what is stored (FDG1017)."""
        t, mask = self.pick([("u8", "255"), ("i16", "32767"), ("u32", "65535"), ("i8", "127"), ("u16", "65535")])
        n, i = self.name("b"), self.name("i")
        k = self.r.randint(0, 20)
        self.emit(f"let {n}: [{t}] = array({k}, 0)")
        e = self.flush(lambda: self.expr(INT, 2))
        self.emit(f"for {i} in 0..len({n}) {{")
        self.scopes.append([{"n": i, "t": INT, "mut": False}])
        e2 = self.expr(INT, 3) if not self.hoist else "1"
        self.scopes.pop()
        if self.chance(0.9):
            self.emit(f"\t{n}[{i}] = ({e} + {i} * {e2}) & {mask}")
        else:
            self.emit(f"\t{n}[{i}] = {e} + {i}")
        self.emit("}")
        self.emit(f"print(sum({n}))")
        self.emit(f"print(join(map({n}, x => str(x)), \",\"))")
        if t == "u8":
            self.emit(f"print(len(str({n})))")
            self.emit(f"print(hash(str({n})))")
        if k and self.chance(0.5):
            self.emit(f"{n}[0] += {self.flush(lambda: self.expr(INT, 2))}")
            self.emit(f"print({n}[0])")

    def big_loop(self):
        """Loops long enough for big strings and arrays (malloc'd items, reused str buffers)."""
        s, a, i = self.name("big"), self.name("ba"), self.name("i")
        n = self.pick([100, 1000, 5000, 20000])
        self.emit(f"var {s} = \"\"")
        self.emit(f"var {a}: [int] = []")
        self.emit(f"for {i} in 0..{n} {{")
        self.emit(f"\t{s} += str({i} % 10)")
        self.emit(f"\tpush({a}, {i} * {self.r.randint(1, 9)} % 1000)")
        if self.chance(0.5):
            self.emit(f"\tlet {self.name('t')} = {s}[len({s}) / 2..]")
        if self.chance(0.5):
            self.emit(f"\t{s} = {s}[..min(len({s}), {self.r.randint(10, 5000)})]")
        self.emit("}")
        self.emit(f"print(len({s}))")
        self.emit(f"print(hash({s}))")
        self.emit(f"print(sum({a}))")
        self.emit(f"print({a}[len({a}) - 1])")
        self.declare(s, STR, True)
        self.declare(a, arr(INT), True)

    def channel_stmt(self):
        """One producer and one consumer: the order of the values is fixed."""
        if self.lam or not self.chan_ok:
            return self.print_stmt()
        c, n = self.name("ch"), self.r.randint(0, 30)
        self.emit(f"let {c}: chan[int] = channel({self.r.randint(1, 4)})")
        self.emit(f"spawn produce({c}, {n}, {self.r.randint(1, 9)})")
        x, t = self.name("x"), self.name("t")
        self.emit(f"var {t}: long = 0")
        self.emit(f"for {x} in {c} {{")
        self.emit(f"\t{t} = {t} * long(31) + long({x})")
        self.emit("}")
        self.emit(f"print({t})")
        self.uses_chan = True

    def par_block(self):
        fs = [f for f in self.callable(INT) + self.callable(STR) + self.callable(LONG) if f["pure"]]
        if not fs or self.lam or self.loops:
            return self.print_stmt()
        names = []
        lines = []
        for _ in range(self.r.randint(1, 3)):
            f = self.pick(fs)
            n = self.name("pb")
            a = self.flush(lambda: self.args(f, 1))
            if f["name"] == "rec":
                a = f"({self.flush(lambda: self.expr(INT, 2))}) % 40, long(1)"
            lines.append(f"\tlet {n} = {f['name']}({a})")
            names.append((n, f["ret"]))
        self.emit("parallel {")
        for l in lines:
            self.emit(l)
        self.emit("}")
        for n, t in names:
            self.emit(f"print({n})")
            self.declare(n, t, False)

    def wide_stmt(self):
        """i128 and u128: they wrap."""
        t = self.pick(["i128", "u128"])
        n = self.name("w")
        a = self.flush(lambda: self.expr(LONG, 2))
        b = self.flush(lambda: self.expr(LONG, 2))
        conv = "i128" if t == "i128" else "u128"
        src = (lambda e: f"{conv}({e})") if t == "i128" else (lambda e: f"u128(u64({e}))")
        self.emit(f"var {n}: {t} = {src(a)}")
        for _ in range(self.r.randint(1, 5)):
            op = self.pick(["*", "+", "-", "^", "|", "&", "/", "%", "<<", ">>"])
            if op in ("/", "%"):
                self.emit(f"{n} = {n} {op} ({src(b)} | {conv}(1))")
            elif op in ("<<", ">>"):
                self.emit(f"{n} = {n} {op} {self.r.randint(0, 127)}")
            else:
                self.emit(f"{n} = {n} {op} {src(self.flush(lambda: self.expr(LONG, 2)))}")
        self.emit(f"print({n})")
        self.emit(f"print(str({n} > {src(b)}) + \" \" + str({n} == {n}))")
        self.emit(f"print(long({n} % {conv}(1000000007)))" if t == "i128" else f"print(u64({n} % u128(u64(1000000007))))")

    def mode_block(self, depth):
        """Statements in `unchecked { }` or `checked { }`, also in one another."""
        word = self.pick(["unchecked", "unchecked", "checked"])
        outer, self.strict = self.strict, word == "checked"
        self.emit(word + " {")
        self.block(self.r.randint(1, 4), depth + 1)
        self.emit("}")
        self.strict = outer

    def wrapped_stmt(self):
        """A value that wrapped, or may have, where the range of an int decides about a check: as index, bound of a
        slice or a loop, size, shift, divisor, small item and condition."""
        if self.lam:
            return self.print_stmt()
        a, w, i, s = self.name("wa"), self.name("w"), self.name("i"), self.name("s")
        k = self.r.randint(1, 9)
        self.emit(f"let {a} = array({k}, {self.r.randint(0, 9)})")
        x = self.unknown(self.flush(lambda: self.expr(INT, 2)))
        y = self.unknown(self.flush(lambda: self.expr(INT, 2)))
        big = self.pick(["2147483647", "2147483600", "65536", "-2147483647", "46341", "1", "3"])
        e = self.pick([f"{x}+{big}", f"({x})*{big}", f"({x})*({y})+{big}", f"{big}-({x})", f"-(({x})-{big})",
                       f"abs(({x})*{big})", f"int(long({x})*long({big}))", f"({x})*31+({y})", f"(({x})&7)+{big}"])
        if self.chance(0.5):
            self.emit(f"let {w} = unchecked({e})")
        else:
            self.emit(f"var {w} = {x}")
            self.emit("unchecked {")
            self.emit(f"\t{w} {self.pick(['+=', '*=', '-='])} {big}")
            self.emit(f"\t{w}{self.pick(['++', '--'])}")
            self.emit("}")
        c = self.r.randint(0, 10)
        low = self.pick(["&7", "&3", "%5", "|0", ">>28", ""]) if self.chance(0.8) else ""
        if c == 0:
            self.emit(f"if {w} < len({a}) && {w} > -3 {{")
            self.emit(f"\tprint({a}[{w}])")
            self.emit("}")
        elif c == 1:
            self.emit(f"{a}[{w}{low}] = 1" if self.chance(0.5) else f"print({a}[{w}{low}])")
        elif c == 2:
            self.emit(f"print(len({a}[min({w}{low}, {k})..]))")
        elif c == 3:
            self.emit(f"var {s} = 0")
            self.emit(f"for {i} in 0..{k} {{")
            self.emit(f"\tunchecked {{ {s} += {a}[{i}*({w}{low})] }}")
            self.emit("}")
            self.emit(f"print({s})")
        elif c == 4:
            self.emit(f"var {s} = 0")
            self.emit(f"for {i} in {w}..unchecked({w}+{self.r.randint(0, 9)}) {{")
            self.emit(f"\t{s} += {i}&3")
            self.emit("}")
            self.emit(f"print({s})")
        elif c == 5:
            self.emit(f"print(len(array(min({w}{low}, 99), 0)))")
        elif c == 6:
            self.emit(f"print($\"{{1<<{w}}} {{{w}>>{w}}} {{7/({w}|1)}} {{{w}%({w}|1)}}\")")
        elif c == 7:
            t = self.pick(["u8", "i8", "u16", "i16", "u32"])
            self.emit(f"let {s}: [{t}] = [0, 0]")
            self.emit(f"unchecked {{ {s}[0] = {w} }}")
            self.emit(f"unchecked {{ {s}[0] += {self.pick(['1', '250', w])} }}")
            self.emit(f"print({s}[0])")
            self.emit(f"print({a}[{s}[0]{self.pick(['&7', '%5'])}])")
        elif c == 8:
            self.emit(f"print($\"{{{w} > 0}} {{unchecked({w}+1) > {w}}} {{abs({w}/2)}}\")")
        elif c == 9:
            # a check of the range, and after it the same value wrapped once more
            self.emit(f"if {w} >= 0 && {w} < {k} {{")
            self.emit(f"\tprint({a}[unchecked({w}+{self.pick(['g_int(2147483647)', '1', '-1', '4'])})])")
            self.emit("}")
        else:
            self.emit(f"print(\"abcdef\"[unchecked({w}{low}+1)])")
        self.emit(f"print({w})")
        self.declare(w, INT, False)

    def errenum_stmt(self):
        """T!E with an enum of the program."""
        if self.lam:
            return self.print_stmt()
        e = self.flush(lambda: self.expr(INT, 1))
        y, er = self.name("y"), self.name("e")
        self.emit(f"if let {y} = small({e}) {{")
        self.emit(f"\tprint({y})")
        self.emit(f"}} else {er} {{")
        self.emit(f"\tmatch {er} {{")
        self.emit("\t\tTooBig(n) => print(\"too big \" + str(n))")
        self.emit("\t\tNegative => print(\"negative\")")
        self.emit("\t}")
        self.emit("}")
        self.emit(f"print(checked_all({self.flush(lambda: self.expr(arr(INT), 1))}) ?? -1)")

    def short_stmt(self):
        """A struct made with the names of its fields only: S { f0, f1: 2 }. A block keeps the names apart."""
        if self.lam:
            return self.print_stmt()
        s = self.pick(list(self.structs))
        short = [f for f, _ in self.structs[s] if self.chance(0.6)]
        self.emit(f"if {self.flush(lambda: self.expr(BOOL, 2))} {{")
        self.ind += 1
        self.fresh_block()
        es = [(f, self.flush(lambda: self.expr(t, 1))) for f, t in self.structs[s] if f in short]
        fs = []
        for f, t in self.structs[s]:
            fs.append(f if f in short else f"{f}: {self.flush(lambda: self.expr(t, 2))}")
        for (f, e), t in zip(es, [t for f, t in self.structs[s] if f in short]):
            self.emit(f"let {f}: {tn(t)} = {e}")
        n = self.name("sh")
        self.emit(f"let {n} = {s} {{ {', '.join(fs)} }}")
        for f, t in self.structs[s]:
            if t in PRINTABLE:
                self.emit(f"print({n}.{f})")
        self.scopes.pop()
        self.ind -= 1
        self.emit("}")

    def round_stmt(self):
        """A loop that makes garbage and keeps only a struct or an enum value in older data: each round may free its
        memory, so what is kept must not be in it. New memory is then used, and the kept values are printed."""
        if self.lam:
            return self.print_stmt()
        small = [("struct", s) for s, fs in self.structs.items() if all(isinstance(t, str) and t != STR or t == ("struct", "S0") for _, t in fs)]
        t = self.pick(small + [("enum", self.pick(list(self.enums)))]) if small else ("enum", self.pick(list(self.enums)))
        o, n, i, g = self.name("old"), self.name("n"), self.name("i"), self.name("g")
        size = self.r.randint(1, 6)
        first = self.flush(lambda: self.expr(t, 1))
        where = self.pick(["item", "item", "map", "var", "opt", "field", "deep", "global"])
        if where == "global" and t[0] != "struct":
            where = "var"  # the first value of a global must not use names of a function
        ty = {"item": f"[{tn(t)}]", "map": f"{{int: {tn(t)}}}", "var": tn(t), "opt": f"{tn(t)}?"}.get(where)
        init = {"item": f"g_repeat[{tn(t)}]({size}, {first})", "map": "{}", "var": first, "opt": "none"}.get(where, first)
        path = o  # what is stored into
        if where in ("field", "deep"):
            # a struct that a statement changes, so not a value struct; `deep`: a struct in it is replaced
            h = f"H{o}"
            self.extra += [f"struct {h} {{", f"\tkept: {tn(t)}", "\tnote: str", "}"]
            self.emit(f"let {o} = {h} {{ kept: {init}, note: \"n\" }}")
            path = f"{o}.kept"
            if where == "deep":
                self.extra += [f"struct D{o} {{", f"\tbox: {h}", "}"]
                self.emit(f"let {o}d = D{o} {{ box: {o} }}")
                path = f"{o}d.box.kept"
        elif where == "global":
            path = f"g_{o}"
            self.extra.append(f"var {path}: {tn(t)} = {self.const_struct(t[1])}")
            self.emit(f"{path} = {init}")
        else:
            self.emit(f"var {o}: {ty} = {init}")
        self.emit(f"var {n} = 0")
        self.lam += 1  # no hoisting: the value is made in the loop
        self.scopes.append([{"n": i, "t": INT, "mut": False}])
        v = self.lit(t) if self.chance(0.2) else self.struct_new(t[1]) if t[0] == "struct" else self.expr(t, 1)
        self.scopes.pop()
        self.lam -= 1
        self.emit(f"for {i} in 0..{self.r.randint(1, 12)} {{")
        self.emit(f"\tlet {g} = \"{'x' * self.r.choice([1, 20, 300])} \"+str({i})")
        self.emit(f"\t{n} += len({g})")
        at = {"item": f"[{i}%{size}]", "map": f"[{i}%3]"}.get(where, "")
        if where == "deep" and self.chance(0.5):
            self.emit(f"\t{o}d.box = H{o} {{ kept: {v}, note: \"m\" }}")
        else:
            self.emit(f"\t{path}{at} = {v}")
        self.emit("}")
        c = self.name("c")
        self.emit(f"let {c} = map(range(0, {self.r.randint(1, 40)}), x => \"c\"+str(x*{n}))")
        self.emit(f"print(len(join({c}, \"\"))+{n})")
        show = self.name("z")

        def out(x):
            if t[0] == "struct":
                for f, ft in self.structs[t[1]]:
                    if ft in PRINTABLE:
                        yield f"print({x}.{f})"
                    else:
                        yield from (f"print({x}.{f}.{h})" for h, ht in self.structs["S0"] if ht in PRINTABLE)
            else:
                yield f"match {x} {{"
                for var, ts in self.enums[t[1]]:
                    ns = [f"w{k}" for k in range(len(ts))]
                    shown = [w for w, wt in zip(ns, ts) if wt in PRINTABLE]
                    pat = f"{var}({', '.join(w if w in shown else '_' for w in ns)})" if ts else var
                    body = "+\" \"+".join([f"str({w})" if wt != STR else w for w, wt in zip(ns, ts) if w in shown] or [q(var)])
                    yield f"\t{pat} => print({body})"
                yield "}"
        if where in ("item", "map"):
            over = o if where == "item" else f"keys({o})"
            self.emit(f"for {show} in {over} {{")
            for l in out(show if where == "item" else f"{o}[{show}]"):
                self.emit("\t" + l)
            self.emit("}")
        elif where == "opt":
            self.emit(f"if let {show} = {o} {{")
            for l in out(show):
                self.emit("\t" + l)
            self.emit("}")
        else:
            for l in out(path):
                self.emit(l)

    def const_struct(self, s):
        zero = {INT: "0", LONG: "long(0)", U64: "u64(0)", F64: "0.0", F32: "f32(0.0)", BOOL: "false", STR: '""'}
        return f"{s} {{ {', '.join(f'{f}: {zero[t] if isinstance(t, str) else self.const_struct(t[1])}' for f, t in self.structs[s])} }}"

    def struct_new(self, s):
        return f"{s} {{ {', '.join(f'{f}: {self.expr(t, 2)}' for f, t in self.structs[s])} }}"

    def keep_loop(self, depth):
        """A loop that makes temporaries and stores some of them into older data (keep loops of spec/memory.md)."""
        outer = self.name("acc")
        t = self.pick([STR, INT, ("struct", self.pick(list(self.structs)))])
        self.emit(f"var {outer}: [{tn(t)}] = []")
        self.declare(outer, arr(t), True)
        m = self.name("mk")
        self.emit(f"var {m}: {{str: {tn(t)}}} = {{}}")
        self.declare(m, mp(STR, t), True)
        i = self.name("i")
        self.emit(f"for {i} in 0..{self.r.randint(1, 30)} {{")
        self.fresh_block()
        self.ind += 1
        self.declare(i, INT, False)
        self.loops += 1
        tmp = self.name("t")
        fs = self.callable(t)
        if fs and self.chance(0.6):
            g = self.pick(fs)
            self.emit(f"let {tmp} = {g['name']}({self.flush(lambda: self.args(g, 1))})")
        else:
            self.emit(f"let {tmp} = {self.flush(lambda: self.expr(t, 1))}")
        self.declare(tmp, t, False)
        for _ in range(self.r.randint(0, 2)):
            self.stmt(depth + 2)
        self.emit(f"if {i} % {self.r.randint(1, 4)} == 0 {{")
        self.emit(f"\tpush({outer}, {tmp})")
        self.emit(f"\t{m}[str({i} % 5)] = {tmp}")
        self.emit("}")
        self.loops -= 1
        self.ind -= 1
        self.scopes.pop()
        self.emit("}")
        self.emit(f"print(len({outer}) + len({m}))")
        if t in PRINTABLE:
            self.emit(f"print(join(map({outer}, x => str(x)), \"|\"))")

    def match_stmt(self, depth):
        if self.chance(0.3):
            # T? or T!
            t = self.pick([INT, STR])
            if self.chance(0.5) and self.callable(res(t)):
                e = self.flush(lambda: self.err_call(t, 1))
                a, b = ("ok", "err")
                bt = STR
            else:
                e = self.flush(lambda: self.expr(opt(t), 1))
                a, b = ("some", "none")
                bt = None
            x = self.name("o")
            self.emit(f"match ({e}) {{")
            self.ind += 1
            self.emit(f"{a}({x}) => {{")
            self.fresh_block()
            self.declare(x, t, False)
            self.block(self.r.randint(1, 2), depth + 1)
            self.scopes.pop()
            self.emit("}")
            if bt:
                y = self.name("e")
                self.emit(f"{b}({y}) => print({y})")
            else:
                self.emit(f"{b} => {{}}")
            self.ind -= 1
            self.emit("}")
            return
        en = self.pick(list(self.enums) + list(self.kinds))
        if en in self.kinds:
            e = self.flush(lambda: self.expr(("kind", en), 1))
            self.emit(f"match ({e}) {{")
            vs = self.kinds[en][:]
            self.r.shuffle(vs)
            cut = self.r.randint(1, len(vs))
            for v in vs[:cut]:
                self.emit(f"\t{v} => print({q(v)})")
            if cut < len(vs):
                self.emit("\t_ => print(\"other\")")
            self.emit("}")
            return
        e = self.flush(lambda: self.expr(("enum", en), 1))
        self.emit(f"match ({e}) {{")
        self.ind += 1
        for var, ts in self.enums[en]:
            ns = [self.name("p") if self.chance(0.8) else "_" for _ in ts]
            pat = f"{var}({', '.join(ns)})" if ts else var
            self.fresh_block()
            for a, t in zip(ns, ts):
                if a != "_":
                    self.declare(a, t, False)
            if self.chance(0.5):
                self.emit(f"{pat} => {{")
                self.block(self.r.randint(1, 3), depth + 1)
                self.emit("}")
            else:
                self.lam += 1
                self.emit(f"{pat} => print({self.expr(self.pick([INT, STR]), 2)})")
                self.lam -= 1
            self.scopes.pop()
        self.ind -= 1
        self.emit("}")

    def iflet_stmt(self, depth):
        t = self.pick([INT, STR, F64])
        x = self.name("y")
        if self.chance(0.5) and self.callable(res(t)):
            e = self.flush(lambda: self.err_call(t, 1))
            err = self.name("e")
            self.emit(f"if let {x} = {e} {{")
            self.fresh_block()
            self.declare(x, t, False)
            self.block(self.r.randint(1, 3), depth + 1)
            self.scopes.pop()
            self.emit(f"}} else {err} {{")
            self.emit(f"\tprint({err})")
            self.emit("}")
            return
        e = self.flush(lambda: self.expr(opt(t), 1))
        self.emit(f"if let {x} = {e} {{")
        self.fresh_block()
        self.declare(x, t, False)
        self.block(self.r.randint(1, 3), depth + 1)
        self.scopes.pop()
        if self.chance(0.5):
            self.emit("} else {")
            self.block(1, depth + 1)
        self.emit("}")

    def parallel_stmt(self):
        """parallel for with slots and a long sum: the body only reads outer data."""
        if self.lam or self.loops or self.strict:
            return self.print_stmt()
        out, tot, i = self.name("out"), self.name("tot"), self.name("i")
        n = self.r.randint(0, 40)
        t = self.pick([INT, F64, STR])
        zero = {INT: "0", F64: "0.0", STR: '""'}[t]
        self.emit(f"let {out} = array({n}, {zero})")
        self.emit(f"var {tot}: long = 0")
        self.lam += 1  # no hoisting: the body is pure expressions
        self.scopes.append([{"n": i, "t": INT, "mut": False}])
        saved = self.funcs
        self.funcs = []  # functions may change their parameters; keep calls out of the body
        v = self.expr(t, 1)
        s = self.expr(INT, 2)
        self.funcs = saved
        self.scopes.pop()
        self.lam -= 1
        self.emit(f"parallel for {i} in 0..{n} {{")
        self.emit(f"\t{out}[{i}] = {v}")
        self.emit(f"\t{tot} += long({s})")
        self.emit("}")
        self.emit(f"print({tot})")
        if t == STR:
            self.emit(f"print(join({out}, \";\"))")
        else:
            self.emit(f"print(join(map({out}, x => str(x)), \";\"))")
        self.declare(out, arr(t), False)

    def spawn_stmt(self):
        fs = [f for f in self.callable(INT) + self.callable(STR) + self.callable(LONG) if f["pure"]]
        if not fs or self.lam:
            return self.print_stmt()
        f = self.pick(fs)
        a = self.flush(lambda: self.args(f, 1))
        if f["name"] == "rec":
            a = f"({self.flush(lambda: self.expr(INT, 2))}) % 40, long(1)"
        n = self.name("task")
        self.emit(f"let {n} = spawn {f['name']}({a})")
        if self.chance(0.5):
            self.emit(f"print({self.flush(lambda: self.expr(STR, 1))})")
        self.emit(f"print(wait({n}))")

    def handoff_stmt(self):
        """A function value given to another thread (`spawn f()`, a timer, a server), which gets a copy of what it
        captured: the function that made it returns, its memory is used again, the data changes afterwards."""
        if self.lam:
            return self.print_stmt()
        self.uses.add("json")
        kind = self.pick(["spawn", "spawn", "spawn", "loop", "loop", "timer", "server"] if not self.loops else ["spawn"])
        h = self.name("hand")
        # what it captures, with names that nothing else changes
        got, lets = [], []
        for _ in range(self.r.randint(1, 3)):
            t = self.pick([arr(INT), arr(STR), mp(STR, INT), ("struct", self.pick(list(self.structs))), STR, INT, arr(F64)])
            n = self.name("cap")
            lets.append(f"let {n}: {tn(t)} = {self.flush(lambda: self.expr(t, 1))}")
            got.append((n, t))
        show = lambda: "+\"/\"+".join(f"json.write({n})" for n, _ in self.r.sample(got, self.r.randint(1, len(got))))
        # functions inside functions, in arrays and in a struct: the same data may be reached in two ways
        f = f"{h}f"
        fns = [f"let {f}0: fn() -> str = () => {show()}"]
        for k in range(self.r.randint(0, 3)):
            before = f"{f}{self.r.randint(0, k)}"
            c = self.r.randint(0, 3)
            if c == 0:
                fns.append(f"let {f}{k + 1}: fn() -> str = () => {before}()+{show()}")
            elif c == 1:
                fns += [f"let {h}a{k} = [{before}, {f}0]", f"let {f}{k + 1}: fn() -> str = () => join(map({h}a{k}, g => g()), \"&\")+{show()}"]
            elif c == 2:
                fns += [f"let {h}s{k} = Held {{ f: {before}, n: [{k}, {self.r.randint(0, 99)}] }}", f"let {f}{k + 1}: fn() -> str = () => {h}s{k}.f()+json.write({h}s{k}.n)"]
            else:
                fns.append(f"let {f}{k + 1}: fn() -> str = () => {before}()+str(len({before}()))+{show()}")
        last = fns[-1].split()[1].rstrip(":")
        self.extra += ["struct Held {", "\tf: fn() -> str", "\tn: [int]", "}"] if "struct Held {" not in self.extra else []
        # the maker, a function that returns right after
        ps = ", ".join(f"{n}: {tn(t)}" for n, t in got)
        args = ", ".join(n for n, _ in got)
        maker = "\n".join("\t" + x for x in fns)
        for x in lets:
            self.emit(x)
        noise = f"print(len(join(map(range(0, {self.r.randint(100, 3000)}), i => str(i*7919)), \"\")))"
        if kind in ("spawn", "loop"):
            self.extra += [f"fn {h}make({ps}) -> task[str] {{", maker, f"\treturn spawn {last}()", "}"]
            if kind == "spawn":
                self.emit(f"let {h}t = {h}make({args})")
                self.emit(noise)
                self.emit(f"print(wait({h}t))")
            else:
                self.emit(f"var {h}ts: [task[str]] = []")
                self.emit(f"for {h}i in 0..{self.r.randint(1, 6)} {{")
                self.emit(f"\tlet {h}x = array({self.r.randint(1, 300)}, {h}i)")
                self.emit(f"\tlet {h}g: fn() -> str = () => str(sum({h}x))+json.write({got[0][0]})")
                self.emit(f"\tpush({h}ts, spawn {h}g())")
                self.emit(f"\tpush({h}ts, {h}make({args}))")
                self.emit("}")
                self.emit(noise)
                self.emit(f"for t in {h}ts {{")
                self.emit("\tprint(wait(t))")
                self.emit("}")
        elif kind == "timer":
            self.uses.add("jobs")
            self.extra += [f"fn {h}make({ps}, c: chan[str]) {{", maker, f"\tjobs.after(0.0, () => send(c, {last}()))", "}"]
            self.emit(f"let {h}c: chan[str] = channel(1)")
            self.emit(f"{h}make({args}, {h}c)")
            self.emit(noise)
            self.emit(f"print(receive({h}c) ?? \"none\")")
        else:
            self.uses.add("http")
            self.extra += [f"fn {h}make({ps}) -> http.Server! {{", maker, f"\treturn http.start(0, r => http.text(200, r.path+{last}()))?", "}"]
            self.emit(f"if let {h}s = {h}make({args}) {{")
            self.emit("\t" + noise)
            for k in range(self.r.randint(1, 3)):
                self.emit(f"\tif let r = http.get(\"http://127.0.0.1:\"+str({h}s.port)+\"/{k}\") {{")
                self.emit("\t\tprint(r.body)")
                self.emit("\t} else e {")
                self.emit("\t\tprint(e)")
                self.emit("\t}")
            self.emit(f"\thttp.stop({h}s)")
            self.emit("} else e {")
            self.emit("\tprint(e)")
            self.emit("}")

    def table_stmt(self):
        """Functions in an array, a map or structs that call each other out of it, so that the data holds itself; called
        here, and from another thread, which gets a copy."""
        if self.lam or self.loops:
            return self.print_stmt()
        h, n = self.name("tab"), self.r.randint(1, 4)
        where = self.pick(["array", "map", "struct"])
        decl, put, get = {
            "array": ("[fn(int) -> int] = []", "push({h}, {f})", "tab_call({h}[{k}], {x})"),
            "map": ("{{str: fn(int) -> int}} = {{}}", '{h}["{k}"] = {f}', 'tab_call({h}[str({k})], {x})'),
            "struct": ("[TabEntry] = []", 'push({h}, TabEntry {{ name: "{k}", run: {f} }})', "{h}[{k}].run({x})"),
        }[where]
        if where != "struct" and "fn tab_call(f: fn(int) -> int, x: int) -> int {" not in self.extra:
            self.extra += ["fn tab_call(f: fn(int) -> int, x: int) -> int {", "\treturn f(x)", "}"]
        if where == "struct" and "struct TabEntry {" not in self.extra:
            self.extra += ["struct TabEntry {", "\tname: str", "\trun: fn(int) -> int", "}"]
        a = self.name("cap")
        body = [f"let {a} = [{', '.join(str(self.r.randint(0, 99)) for _ in range(self.r.randint(1, 5)))}]", f"let {h}: " + decl.format()]
        for k in range(n + 1):
            # entry 0 calls nothing, and all the others get there when n is used up
            calls = "+".join(get.format(h=h, k=f"{self.r.randint(1, n)}*min(1, max(0, n-{d}))", x=f"n-{d}") for d in [self.r.randint(1, 3)] for _ in range(self.r.randint(1, 2)))
            f = f"n => ({calls})%1000+{self.r.randint(0, 9)}" if k else f"n => {a}[0]+n"
            if where != "struct":
                f = "(" + f + ")"
            body.append(put.format(h=h, k=k, f=f))
        top = get.format(h=h, k=self.r.randint(1, n) if where != "map" else str(self.r.randint(1, n)), x="n")
        depth = self.r.randint(0, 9)
        if self.chance(0.5):  # it outlives the function that made it
            self.extra += [f"fn {h}make() -> fn(int) -> int {{"] + ["\t" + b for b in body] + [f"\treturn n => {top}+len({h})", "}"]
            self.emit(f"let {h}f = {h}make()")
        else:
            for b in body:
                self.emit(b)
            self.emit(f"let {h}f: fn(int) -> int = n => {top}+len({h})")
        self.emit(f"print({h}f({depth}))")
        if self.chance(0.6):
            self.emit(f"let {h}g: fn() -> int = () => {h}f({depth})")
            self.emit(f"let {h}t = spawn {h}g()")
            self.emit(f"print(len(join(map(range(0, {self.r.randint(100, 2000)}), i => str(i)), \"\")))")
            self.emit(f"print(wait({h}t))")

    def shared_stmt(self):
        """One http.Stream or websocket.Socket used by several tasks, sometimes closed meanwhile. Printed is only what
        does not depend on their order: how much all of them got together, when nobody closed it."""
        if self.lam or self.loops:
            return self.print_stmt()
        h, tasks, ri = self.name("conn"), self.r.randint(2, 4), self.r.randint
        if self.chance(0.5):
            self.uses.add("http")
            if "fn conn_read(s: http.Stream, most: int) -> int {" not in self.extra:
                self.extra += ["fn conn_body(n: int) -> str {", "\tlet a: [str] = array(n, \"0123456789\")", "\treturn join(a, \"\")", "}",
                               "fn conn_read(s: http.Stream, most: int) -> int {", "\tvar n = 0", "\tfor _ in 0..most {", "\t\tif let part = http.read(s) {",
                               "\t\t\tif part == \"\" { return n }", "\t\t\tn += len(part)", "\t\t} else { return n }", "\t}", "\thttp.close(s)", "\treturn n", "}"]
            size = self.pick([0, 1, 100, 5000, 60000])
            self.extra += [f"fn {h}run() -> ! {{", f"\tlet server = http.start(0, r => http.text(200, conn_body({size})))?",
                           "\tlet local_url = \"http://127.0.0.1:\"+str(server.port)+\"/\"", f"\tfor i in 0..{ri(1, 4)} {{", "\t\tlet s = http.open(http.request(\"GET\", local_url))?",
                           "\t\tvar ts: [task[int]] = []", f"\t\tfor _ in 0..{tasks} {{ push(ts, spawn conn_read(s, 1000000)) }}", "\t\tvar n = 0",
                           "\t\tfor t in ts { n += wait(t) }", "\t\tprint(n)", "\t\thttp.close(s)"]
            if self.chance(0.7):
                self.extra += ["\t\tlet cut = http.open(http.request(\"GET\", local_url))?", f"\t\tvar us: [task[int]] = []", f"\t\tfor k in 0..{tasks} {{ push(us, spawn conn_read(cut, 1+k*{ri(0, 9)})) }}",
                               *(["\t\thttp.close(cut)"] if self.chance(0.5) else []), "\t\tlet next = http.open(http.request(\"GET\", local_url))?", "\t\tfor t in us { wait(t) }",
                               "\t\thttp.close(cut)", "\t\tprint(conn_read(next, 1000000))"]
            self.extra += ["\t}", "\thttp.stop(server)", "}"]
        else:
            self.uses.add("websocket")
            if "fn conn_echo(ws: websocket.Socket) {" not in self.extra:
                self.extra += ["fn conn_echo(ws: websocket.Socket) {", "\twhile true {", "\t\tif let m = websocket.receive(ws) {", "\t\t\tif let _ = websocket.send(ws, m+m) {} else { return }",
                               "\t\t} else { return }", "\t}", "}",
                               "fn conn_say(ws: websocket.Socket, n: int) -> int {", "\tfor i in 0..n {", "\t\tif let _ = websocket.send(ws, \"m\"+str(i%10)) {} else { return i }", "\t}", "\treturn n", "}",
                               "fn conn_hear(ws: websocket.Socket, n: int) -> int {", "\tvar got = 0", "\tfor i in 0..n {", "\t\tif let m = websocket.receive(ws) { got += len(m) } else { return got }", "\t}", "\treturn got", "}"]
            n = ri(1, 60)
            self.extra += [f"fn {h}run() -> ! {{", "\tlet server = websocket.start(0, ws => conn_echo(ws))?", "\tlet local_url = \"ws://127.0.0.1:\"+str(server.port)+\"/\"",
                           f"\tfor i in 0..{ri(1, 4)} {{", "\t\tlet ws = websocket.connect(local_url)?", "\t\tvar ts: [task[int]] = []", "\t\tvar us: [task[int]] = []",
                           f"\t\tfor _ in 0..{tasks} {{", f"\t\t\tpush(ts, spawn conn_hear(ws, {n}))", f"\t\t\tpush(us, spawn conn_say(ws, {n}))", "\t\t}",
                           "\t\tvar a = 0", "\t\tfor t in ts { a += wait(t) }", "\t\tfor t in us { a += wait(t) }", "\t\tprint(a)", "\t\twebsocket.close(ws)", "\t\tprint(websocket.is_open(ws))"]
            if self.chance(0.7):
                self.extra += ["\t\tlet cut = websocket.connect(local_url)?", f"\t\tlet x = spawn conn_hear(cut, 1000000)", f"\t\tlet y = spawn conn_say(cut, {ri(1, 200)})", f"\t\tconn_say(cut, {ri(0, 50)})",
                               "\t\twebsocket.close(cut)", "\t\tlet next = websocket.connect(local_url)?", "\t\twait(x)", "\t\twait(y)", "\t\twebsocket.close(cut)", "\t\tprint(websocket.is_open(next))", "\t\twebsocket.close(next)"]
            self.extra += ["\t}", "\twebsocket.stop(server)", "}"]
        self.emit(f"if let _ = {h}run() {{}} else e {{")
        self.emit("\tprint(e)")
        self.emit("}")

    def lend_ops(self):
        """Changes of a [str] at the place P in round r: lines of Fledge, and the same for a list of Python."""
        out = []
        for _ in range(self.pick([1, 1, 1, 2, 3])):
            c, k = self.r.randint(0, 5), self.r.randint(0, 9)
            if c <= 1:
                out.append(([f"push(P, \"t{k}.\"+str(r))"], lambda a, r, k=k: a.append(f"t{k}.{r}")))
            elif c == 2:
                m = self.r.randint(2, 6)
                out.append(([f"for i in 0..{m} {{", "\tpush(P, \"l\"+str(r*10+i))", "}"], lambda a, r, m=m: a.extend(f"l{r * 10 + i}" for i in range(m))))
            elif c == 3:
                out.append((["if len(P) > 0 {", f"\tP[(r+{k})%len(P)] = \"s{k}.\"+str(r)", "}"], lambda a, r, k=k: a and a.__setitem__((r + k) % len(a), f"s{k}.{r}")))
            elif c == 4:
                out.append((["if len(P) > 0 {", f"\tP[(r+{k})%len(P)] += \"+\"+str(r)", "}"], lambda a, r, k=k: a and a.__setitem__((r + k) % len(a), a[(r + k) % len(a)] + f"+{r}")))
            else:
                out.append(([f"insert(P, 0, \"i{k}.\"+str(r))"], lambda a, r, k=k: a.insert(0, f"i{k}.{r}")))
        return out

    def lend_stmt(self):
        """Arrays from before a loop, which each round puts into something new and changes there, mostly in other
        functions, with texts made in that round. Then memory is freed and used again. What the arrays hold at the
        end is known here, so that it is found when all modes are wrong alike."""
        if self.lam:
            return self.print_stmt()
        h = self.name("lend")
        if "struct LendBox {" not in self.extra:
            self.extra += ["struct LendBox {", "\ttoks: [str]", "\tn: int", "}", "struct LendDeep {", "\tbox: LendBox", "\tat: {str: [str]}", "}",
                           "enum LendKind { full([str]), empty }",
                           "fn lend_junk(r: int) -> int {", "\tvar n = 0", "\tlet a: [str] = []", "\tfor i in 0..40 {", "\t\tpush(a, \"XXXXXXXX\"+str(i*r))",
                           "\t\tn += len(a[i])", "\t}", "\treturn n", "}",
                           "fn lend_box(a: [str]) -> LendBox {", "\treturn LendBox { toks: a, n: 0 }", "}",
                           "fn lend_pick(a: [[str]], i: int) -> [str] {", "\treturn a[i]", "}",
                           "fn lend_call(f: fn(int), r: int) {", "\tf(r)", "}"]
        put = lambda ops, place, tab: [tab + l.replace("P", place) for ls, _ in ops for l in ls]
        rounds = self.r.randint(3, 9)
        sim = [[f"o{i}" for i in range(self.r.randint(0, 3))] for _ in range(2)]
        for k in range(2):
            self.emit(f"let {h}v{k}: [str] = [" + ", ".join(f'"{x}"' for x in sim[k]) + "]")
        body, steps = [], []  # steps: (which of the two arrays in round r, changes)
        for j in range(self.r.randint(1, 2)):
            o, k = f"{h}o{j}", self.r.randint(0, 1)
            c, d = f"{h}v{k}", f"{h}v{1 - k}"
            which = lambda r, k=k: k
            shape = self.r.randint(0, 13)
            if shape <= 1 or shape > 10:
                body.append(f"let {o} = LendBox {{ toks: {c}, n: r }}")
                place, arg, kind = f"{o}.toks", o, "LendBox"
            elif shape == 2:
                body.append(f"let {o} = LendDeep {{ box: LendBox {{ toks: {c}, n: 0 }}, at: {{ \"x\": {d} }} }}")
                place, arg, kind = f"{o}.box.toks", f"{o}.box", "LendBox"
            elif shape == 3:
                body.append(f"let {o} = LendDeep {{ box: LendBox {{ toks: {d}, n: 0 }}, at: {{ \"x\": {c} }} }}")
                place, arg, kind = f"{o}.at[\"x\"]", f"{o}.at[\"x\"]", "[str]"
            elif shape == 4:
                body += [f"let {o}: {{str: [str]}} = {{}}", f"{o}[\"x\"] = {c}"]
                place, arg, kind = f"{o}[\"x\"]", f"{o}[\"x\"]", "[str]"
            elif shape == 5:
                body.append(f"let {o} = [{c}, {d}]")
                place, arg, kind = f"{o}[0]", f"{o}[0]", "[str]"
            elif shape == 6:
                body += [f"let {o}: [[str]] = []", f"push({o}, {c})"]
                place, arg, kind = f"{o}[0]", f"{o}[0]", "[str]"
            elif shape == 7:
                body.append(f"let {o} = LendKind.full({c})")
                place, arg, kind = None, o, "LendKind"
            elif shape == 8:
                body.append(f"let {o} = lend_box({c})")
                place, arg, kind = f"{o}.toks", o, "LendBox"
            elif shape == 9:
                body += [f"let {o} = LendBox {{ toks: [], n: r }}", f"{o}.toks = {c}"]
                place, arg, kind = f"{o}.toks", o, "LendBox"
            else:
                body.append(f"let {o} = lend_pick([{c}, {d}], r%2)")
                which = lambda r, k=k: k if r % 2 == 0 else 1 - k
                place, arg, kind = o, o, "[str]"
            # directly, in a function, or in one behind another
            ops = self.lend_ops()
            way = self.r.randint(0, 4) if place else self.r.randint(1, 3)
            f = f"{h}f{j}"
            if way == 0:
                body += put(ops, place, "")
            else:
                if kind == "LendKind":
                    self.extra += [f"fn {f}a(a: [str], r: int) {{"] + put(ops, "a", "\t") + ["}", f"fn {f}(o: LendKind, r: int) {{", "\tmatch o {", f"\t\tfull(a) => {f}a(a, r)", "\t\tempty => {}", "\t}", "}"]
                else:
                    self.extra += [f"fn {f}(o: {kind}, r: int) {{"] + put(ops, "o.toks" if kind == "LendBox" else "o", "\t") + ["}"]
                if way == 2:
                    self.extra += [f"fn {f}b(o: {kind}, r: int) {{", f"\t{f}(o, r)", "}"]
                body.append(f"lend_call(i => {f}({arg}, i), r)" if way == 4 else f"{f}b({arg}, r)" if way == 2 else f"{f}({arg}, r)")
            steps.append((which, ops))
            if place and self.chance(0.4):
                ops = self.lend_ops()
                body += put(ops, place, "")
                steps.append((which, ops))
        for r in range(rounds):
            for which, ops in steps:
                for _, do in ops:
                    do(sim[which(r)], r)
        self.emit(f"var {h}n = 0")
        self.emit(f"for r in 0..{rounds} {{")
        for l in body + self.r.sample([f"{h}n += lend_junk(r)", f'let {h}z = "zz"+str(r)+"zzzzzzzzzzzzzzzz"', f"{h}n += len(join([\"u\"+str(r), \"w\"+str(r)], \"-\"))"], self.r.randint(1, 3)):
            self.emit("\t" + l)
        self.emit("}")
        for k in range(2):
            self.emit(f"print(join({h}v{k}, \" \"))")
            self.emit(f"if join({h}v{k}, \" \") != \"{' '.join(sim[k])}\" {{")
            self.emit("\tprint(\"SELFCHECK failed\")")
            self.emit("}")
        self.emit(f"print({h}n)")

    def choice_stmt(self):
        """A container that is sometimes older than all rounds of a loop and sometimes made in this one, chosen in the
        loop and filled in an inner one until it grows; in a function that is called often, with memory made in between.
        What the old one holds at the end is known here."""
        if self.lam or self.loops:
            return self.print_stmt()
        h, ri = self.name("choice"), self.r.randint
        kind = self.pick(["map", "array", "struct", "text"])
        if "struct ChoiceBox {" not in self.extra:
            self.extra += ["struct ChoiceBox {", "\tm: {str: str}", "\ta: [str]", "}",
                           "fn choice_text(i: int) -> str {", "\treturn \"text number \"+str(i)+\" that is long enough\"", "}",
                           "fn choice_sum(m: {str: str}, a: [str], s: str) -> int {", "\tvar n = len(s)",
                           "\tfor k in keys(m) { n += int(k[12])*3+len(m[k])+int(m[k][12])*7 }",
                           "\tfor i in 0..len(a) { n = (n*31+int(a[i][12])+len(a[i]))%1000003 }", "\treturn n", "}"]
        typ, empty, total = {"map": ("{str: str}", "{}", "choice_sum({x}, [], \"\")"), "array": ("[str]", "[]", "choice_sum({{}}, {x}, \"\")"),
                             "struct": ("ChoiceBox", "ChoiceBox { m: {}, a: [] }", "choice_sum({x}.m, {x}.a, \"\")"),
                             "text": ("str", "\"\"", "choice_sum({{}}, [], {x})")}[kind]
        rounds, inner, calls = ri(2, 8), ri(1, 3), ri(3, 20)
        most = self.pick([5, 40, 300, 1500, 3000])
        most = max(3, min(most, 120000 // (rounds * inner * calls)))
        keys, m, at = max(1, most * ri(5, 10) // 10), ri(2, 5), ri(0, 1)
        swap = ri(0, rounds - 1) if self.chance(0.3) else -1  # in this round the new one takes the place of the old
        back = kind == "text"  # texts are values: what was added has to be stored
        way = ri(0, 2)
        if way == 0:
            choose = [f"var p = match (r+k)%{m} {{ {at} => old, _ => young }}"]
        elif way == 1:
            choose = ["var p = young", f"if (r+k)%{m} == {at} {{ p = old }}"]
        else:
            self.extra += [f"fn {h}pick(a: {typ}, b: {typ}, first: bool) -> {typ} {{", "\tif first { return a }", "\treturn b", "}"]
            choose = [f"var p = {h}pick(old, young, (r+k)%{m} == {at})"]
        fill = {"map": [f"p[choice_text(i%{keys})] = choice_text(i+r)"], "array": ["push(p, choice_text(i+r))"],
                "struct": [f"p.m[choice_text(i%{keys})] = choice_text(i+r)", "push(p.a, choice_text(i+r))"], "text": ["p += str(i%10)"]}[kind]
        self.extra += [f"fn {h}(n0: int) -> int {{", f"\tvar old: {typ} = {empty}", "\tvar n = n0", f"\tfor r in 0..{rounds} {{", f"\t\tvar young: {typ} = {empty}",
                       f"\t\tfor k in 0..{inner} {{", *["\t\t\t" + c for c in choose], f"\t\t\tfor i in 0..{most} {{",
                       *(["\t\t\t\tlet junk = choice_text(i+1)"] if self.chance(0.7) else []), *["\t\t\t\t" + f for f in fill], "\t\t\t}",
                       *([f"\t\t\tif (r+k)%{m} == {at} {{ old = p }} else {{ young = p }}"] if back else []), "\t\t}",
                       f"\t\tn = (n+{total.format(x='young')})%1000003", *([f"\t\tif r == {swap} {{ old = young }}"] if swap >= 0 else []), "\t}",
                       f"\treturn (n+{total.format(x='old')})%1000003", "}"]
        # the same in Python
        text = lambda i: f"text number {i} that is long enough"
        def summed(x):
            mp, arr, s = x
            n = len(s[0]) + sum(ord(k[12]) * 3 + len(v) + ord(v[12]) * 7 for k, v in mp.items())
            for v in arr:
                n = (n * 31 + ord(v[12]) + len(v)) % 1000003
            return n
        new = lambda: ({}, [], [""])
        old, n = new(), 0
        for r in range(rounds):
            young = new()
            for k in range(inner):
                mp, arr, s = old if (r + k) % m == at else young
                for i in range(most):
                    if kind in ("map", "struct"):
                        mp[text(i % keys)] = text(i + r)
                    if kind in ("array", "struct"):
                        arr.append(text(i + r))
                    if kind == "text":
                        s[0] += str(i % 10)
            n = (n + summed(young)) % 1000003
            if r == swap:
                old = young
        n = (n + summed(old)) % 1000003
        self.emit(f"var {h}t = 0")
        self.emit(f"for i in 0..{calls} {{")
        self.emit("\tlet waste = choice_text(i)")
        self.emit(f"\t{h}t = ({h}t+{h}(i))%1000003+len(waste)-len(waste)")
        self.emit("}")
        self.emit(f"print({h}t)")
        self.emit(f"if {h}t != {(n * calls + calls * (calls - 1) // 2) % 1000003} {{")
        self.emit("\tprint(\"SELFCHECK failed\")")
        self.emit("}")

    def codec_stmt(self):
        """Instances of generic structs, enums with values (also recursive) and `T?` through json and reflect: written,
        read back and written again, alone and inside each other's calls. Some instances are only used."""
        r, p = self.r, self.name("C").upper()
        self.uses |= {"json", "reflect"}
        box, en = p + "Box", p + "En"
        basic = {"int": lambda d: str(r.randint(-9, 99)), "str": lambda d: r.choice(['"a b"', '""', '"q\\"\\\\é"']), "bool": lambda d: r.choice(["true", "false"]),
                 "f64": lambda d: r.choice(["0.5", "-2.0", "1e300"]), "long": lambda d: str(r.randint(0, 1 << 60))}
        fields = [("v", "T")] + r.sample([("r", "int"), ("xs", "[T]"), ("o", "T?"), ("m", "{str: T}"), ("s", "str")], r.randint(0, 3))
        r.shuffle(fields)
        variants = [(f"{p}V{k}", [r.choice([*basic, "[int]", en, f"[{en}]", "int?", f"{box}[int]"]) for _ in range(r.randint(1, 2))]) for k in range(r.randint(1, 3))]
        none = r.random() < 0.6 or any(en in t for _, ts in variants for t in ts)
        if none:  # a variant without values ends the recursion; it stands anywhere, also last
            variants.insert(r.randint(0, len(variants)), (p + "No", []))
        self.extra.append(f"struct {box}[T] {{\n" + "".join(f"\t{f}: {t}\n" for f, t in fields) + "}\n")
        self.extra.append(f"enum {en} {{\n" + "".join(f"\t{v}" + (f"({', '.join(ts)})" if ts else "") + "\n" for v, ts in variants) + "}\n")

        def value(t, d):
            if t in basic:
                return basic[t](d)
            if t.endswith("?"):
                return "none" if r.random() < 0.4 else value(t[:-1], d + 1)
            if t == en:
                v, ts = r.choice([x for x in variants if d < 3 or not x[1]] or variants)
                return f"{en}.{v}" + (f"({', '.join(value(x, d + 1) for x in ts)})" if ts else "")
            if t.startswith(box):
                inner = t[len(box) + 1:-1]
                return f"{box} {{ " + ", ".join(f"{f}: {value(x.replace('T', inner), d + 1)}" for f, x in fields) + " }"
            if t.startswith("{"):
                return "{" + ", ".join(f'"{k}": {value(t[6:-1], d + 1)}' for k in "ab"[:r.randint(1, 2)]) + "}"
            return "[" + ", ".join(value(t[1:-1], d + 1) for _ in range(r.randint(1, 2))) + "]"

        types = r.sample([f"{box}[{t}]" for t in (*basic, "[int]", en)] + [f"{box}[{box}[int]]", en, f"[{en}]", f"[{box}[str]]", f"{{str: {en}}}"], r.randint(2, 5))
        for t in types:
            x, b = self.name("cx"), self.name("cb")
            v = value(t, 0)
            used = t.startswith(box) and r.random() < 0.3
            if box in t and not used:  # json.read and reflect.decode take no `Box[int]` as the type: in a struct
                self.extra.append(f"struct {p}In{x} {{\n\tx: {t}\n}}\n")
                t, v = f"{p}In{x}", f"{p}In{x} {{ x: {v} }}"
            self.emit(f"let {x}: {t} = {v}")
            if used:
                self.emit(f"print({x}.v)" if t[len(box) + 1:-1] in basic else f"print(len([{x}]))")
                continue
            how = r.sample(["json", "reflect", "both", "twice"], r.randint(1, 3))
            self.emit(f"print(json.write({x}))")
            if "json" in how:
                self.emit(f"if let {b} = json.read({t}, json.write({x})) {{")
                self.emit(f'\tif json.write({b}) != json.write({x}) {{ print("SELFCHECK failed: json") }}')
                self.emit("} else { print(\"SELFCHECK failed: json.read\") }")
            if "reflect" in how:
                self.emit(f"if let {b} = reflect.decode({t}, reflect.encode({x})) {{")
                self.emit(f'\tif json.write({b}) != json.write({x}) {{ print("SELFCHECK failed: reflect") }}')
                self.emit("} else { print(\"SELFCHECK failed: reflect.decode\") }")
            if "both" in how:
                self.emit(f"print(json.write(reflect.decode({t}, reflect.encode({x}))??{x}))")
            if "twice" in how:
                self.emit(f"print(len(reflect.encode(json.read({t}, json.write({x}))??{x})))")
            if r.random() < 0.3:
                self.emit(f"print(reflect.name({t})+join(reflect.fields({t}), \" \"))" if t == en else f"print(reflect.id({t}) != 0)")

    def keep_stmt(self):
        """Things made before a loop get something new in each round, in every way in which the language can reach a
        store: directly, in a function given by name or as a closure, in the functions that take functions, in a job,
        under a lock, in the slots of `parallel for`. Each round also makes and drops memory. Read is after the loop,
        and compared with what has to be there."""
        if self.lam or self.loops:
            return self.print_stmt()
        h, ri, pick = self.name("keep"), self.r.randint, self.pick
        if "struct KeepItem {" not in self.extra:
            self.extra += ["struct KeepSub {", "\tname: str", "\ttags: [str]", "}",
                           "struct KeepItem {", "\tn: int", "\tnow: int", "\tlast: str", "\tlog: [str]", "\topt: str?", "\tat: {str: str}", "\tsub: KeepSub", "}",
                           "struct KeepRun {", "\tf: fn(KeepItem) -> bool", "}",
                           "fn keep_text(i: int) -> str {", "\treturn \"text number \"+str(i)+\" that is long enough\"", "}",
                           "fn keep_waste(r: int) -> int {", "\tlet a = map(range(0, 20), i => keep_text(i*7+r))", "\treturn len(a)", "}",
                           "fn keep_sub(i: int) -> KeepSub {", "\treturn KeepSub { name: keep_text(i), tags: [keep_text(i+1)] }", "}",
                           "fn keep_item(i: int) -> KeepItem {", "\treturn KeepItem { n: i, now: 0, last: \"\", log: [], opt: none, at: {}, sub: KeepSub { name: \"\", tags: [] } }", "}",
                           "fn keep_each(all: [KeepItem], f: fn(KeepItem) -> bool) -> int {", "\tvar n = 0", "\tfor p in all { if f(p) { n++ } }", "\treturn n", "}"]
        size, rounds = ri(2, 40), pick([2, 3, 5, 5, 8, 60])
        # the rounds that reach the store: all up to a `break`
        stop = ri(0, rounds - 1) if self.chance(0.2) else rounds
        skip = ri(0, rounds - 1) if self.chance(0.2) else -1
        done = [r for r in range(rounds) if r <= stop]
        last = done[-1]
        way = pick(["for", "index", "closure", "name", "param", "map", "filter", "any", "count", "sort_by", "field", "graph", "lock", "slots", "slots", "slots", "lines"])
        before, body, good = [], [], []
        if way == "slots":
            typ, empty, new, same = pick([
                ("[str]", '""', "keep_text(i+r)", "out[i] == keep_text(i+LAST)"),
                ("[[str]]", '[""]', "[keep_text(i), keep_text(i+r)]", "out[i][1] == keep_text(i+LAST) && out[i][0] == keep_text(i)"),
                ("[str?]", "none", "keep_text(i+r)", '(out[i] ?? "") == keep_text(i+LAST)'),
                ("[{str: str}]", '{"a": ""}', '{"a": keep_text(i+r)}', 'out[i]["a"] == keep_text(i+LAST)'),
                ("[KeepSub]", 'KeepSub { name: "", tags: [] }', "keep_sub(i+r)", "out[i].name == keep_text(i+LAST) && out[i].tags[0] == keep_text(i+LAST+1)"),
                ("[KeepSub]", 'KeepSub { name: "", tags: [] }', "KeepSub { name: keep_text(i+r), tags: [keep_text(i+r+1), \"x\"] }", "out[i].name == keep_text(i+LAST) && out[i].tags[0] == keep_text(i+LAST+1)")])
            before = [f"let out: {typ} = array({size}, {empty})"]
            body = [f"parallel for i in 0..{size} {{ out[i] = {new} }}"] if self.chance(0.6) else \
                   [f"parallel for i in 0..{size} {{", "\tlet part = keep_waste(i)", f"\tif part > 0 {{ out[i] = {new} }}", "}"]
            if self.chance(0.25):  # the slot is written in an arm of a `match` that gives a value
                body = [f"parallel for i in 0..{size} {{", "\tlet part = match (i+keep_waste(i))%2 {", "\t\t0 => {", f"\t\t\tout[i] = {new}", "\t\t\tcontinue", "\t\t}", "\t\t_ => 1", "\t}", "\tseen[i] = part", "}"]
                before += [f"let seen = array({size}, 0)", f"for i in 0..{size} {{ out[i] = {new.replace('+r', f'+{last}')} }}"]  # the slots of the other arm
            good = [f"for i in 0..{size} {{ if {same.replace('LAST', str(last))} {{ ok++ }} }}"]
        elif way == "lines":
            size = 1
            before = ["let log: [str] = []", 'var end = ""']
            body = ["parallel {", "\tlet a = keep_text(r)", "\tlet b = keep_text(r+1)", "}", "push(log, a)", "end = b"]
            good = [f"if log[len(log)-1] == keep_text({last}) && log[0] == keep_text(0) && end == keep_text({last + 1}) {{ ok++ }}"]
        else:
            # (store, what has to be there): R is the round
            often = way == "sort_by"  # called an unknown number of times for each
            stores = [("p.last = keep_text(p.n+R)", f"p.last == keep_text(p.n+{last})"), ("p.opt = keep_text(p.n+R)", f'(p.opt ?? "") == keep_text(p.n+{last})'),
                      ("p.log = [keep_text(p.n+R)]", f"p.log[0] == keep_text(p.n+{last})"), ('p.at["k"] = keep_text(p.n+R)', f'p.at["k"] == keep_text(p.n+{last})'),
                      ("p.sub = keep_sub(p.n+R)", f"p.sub.tags[0] == keep_text(p.n+{last + 1})"), ("p.sub.name = keep_text(p.n+R)", f"p.sub.name == keep_text(p.n+{last})")]
            if not often:
                stores += [("push(p.log, keep_text(p.n+R))", f"len(p.log) == {len(done)} && p.log[0] == keep_text(p.n) && p.log[{len(done) - 1}] == keep_text(p.n+{last})"),
                           ("p.at[str(R)] = keep_text(p.n+R)", f'p.at["0"] == keep_text(p.n) && p.at["{last}"] == keep_text(p.n+{last})')]
            chosen = self.r.sample(stores, ri(1, 3))
            if sum(".log" in c[0] for c in chosen) > 1:
                chosen = chosen[:1]
            put = lambda tab, R, v="p": [tab + c[0].replace("R)", R + ")").replace("p.", v + ".") for c in chosen]
            deep = self.chance(0.3)  # one more function between
            if deep:
                self.extra += [f"fn {h}put(p: KeepItem, r: int) {{"] + put("\t", "r") + ["}"]
            self.extra += [f"fn {h}mark(p: KeepItem) -> bool {{"] + ([f"\t{h}put(p, p.now)"] if deep else put("\t", "p.now")) + [f"\treturn p.n < {pick([0, 0, 3, 99])}", "}"]
            if often:
                self.extra += [f"fn {h}cmp(a: KeepItem, b: KeepItem) -> bool {{"] + ([f"\t{h}put(a, a.now)", f"\t{h}put(b, b.now)"] if deep else put("\t", "a.now", "a") + put("\t", "b.now", "b")) + \
                              [pick(["\treturn a.n < b.n", "\treturn a.n > b.n"]), "}"]
            f = pick([f"{h}mark", f"p => {h}mark(p)"])
            before = [f"let all = map(range(0, {size}), i => keep_item(i*37%{size}))"]
            if way == "any":  # goes on until one is true
                f = pick([f"p => {h}mark(p) && p.n > 100"])
            body = ["for p in all { p.now = r }"] + {
                "for": ["for p in all {"] + put("\t", "r") + ["}"], "index": [f"for i in 0..{size} {{ {h}mark(all[i]) }}"],
                "closure": [f"let f: fn(KeepItem) -> bool = p => {h}mark(p)", "for p in all { f(p) }"], "name": [f"let f = {h}mark", "for p in all { f(p) }"],
                "param": [f"n += keep_each(all, {f})"], "map": [f"n += len(map(all, {f}))"], "filter": [f"n += len(filter(all, {f}))"], "any": [f"if any(all, {f}) {{ n++ }}"],
                "count": [f"n += count(all, {f})"], "sort_by": [f"sort_by(all, {pick([h + 'cmp', f'(a, b) => {h}cmp(a, b)'])})"], "field": ["for p in all { k.f(p) }"],
                "graph": ["run(g)"], "lock": ["lock m as held { for p in held {", "\tp.now = r", f"\t{h}mark(p)", "} }"]}[way]
            if way == "field":
                before.append(f"let k = KeepRun {{ f: {h}mark }}")
            if way == "graph":
                before += ["let g = graph()", f"job(g, () => {h}job(all))"]
                self.extra += [f"fn {h}job(all: [KeepItem]) {{", f"\tfor p in all {{ {h}mark(p) }}", "}"]
            test = f"for p in HERE {{ if {' && '.join(c[1] for c in chosen)} {{ ok++ }} }}"
            if way == "lock":
                before.append("let m = mutex(all)")
                body = body[1:]
                good = ["lock m as held { " + test.replace("HERE", "held") + " }"]
            else:
                good = [test.replace("HERE", "all")]
        junk = pick([["n += keep_waste(r)"], ["let junk = keep_text(r)"], ["n += keep_waste(r)", "let junk = keep_text(r)"], []])
        lines = (junk + body if self.chance(0.3) else body + [f"if r == {skip} {{ continue }}"] * (skip >= 0) + [f"if r == {stop} {{ break }}"] * (stop < rounds) + junk)
        if stop < rounds and not any("break" in l for l in lines):
            lines.append(f"if r == {stop} {{ break }}")
        loop = ri(0, 2)
        if loop == 2 and skip >= 0:
            loop = 0  # `continue` would skip the step
        head = [f"for r in 0..{rounds} {{", f"for r in range(0, {rounds}) {{", f"while r < {rounds} {{"][loop]
        run = before + ["var n = 0"] + (["var r = 0"] if loop == 2 else []) + [head] + ["\t" + l for l in lines] + (["\tr++"] if loop == 2 else []) + ["}", "n += keep_waste(1)", "var ok = 0"] + good + \
            ["if n < 0 { return n }", "return ok"]
        self.extra += [f"fn {h}(times: int) -> int {{"] + ["\t" + l for l in run] + ["}"]
        calls, host = ri(1, 6), pick(["call", "call", "call", "spawn", "handler"])
        if way in ("graph",) and host != "call":
            host = "call"  # graphs belong to the main thread
        if host == "handler":
            self.uses.add("http")
            self.extra += [f"fn {h}serve() -> int! {{", f"\tlet server = http.start(0, r => http.text(200, str({h}(1))))?", "\tvar t = 0", f"\tfor i in 0..{calls} {{",
                           "\t\tt += int(http.get(\"http://127.0.0.1:\"+str(server.port)+\"/\")?.body)", "\t}", "\thttp.stop(server)", "\treturn t", "}"]
            self.emit(f"var {h}t = 0-1")
            self.emit(f"if let got = {h}serve() {{ {h}t = got }}")
        else:
            self.emit(f"var {h}t = 0")
            self.emit(f"for i in 0..{calls} {{")
            self.emit("\tlet junk = keep_text(i)")
            self.emit(f"\t{h}t += " + (f"wait(spawn {h}(i))" if host == "spawn" else f"{h}(i)"))
            self.emit("}")
        self.emit(f"print({h}t)")
        self.emit(f"if {h}t != {size * calls} {{")
        self.emit("\tprint(\"SELFCHECK failed\")")
        self.emit("}")

    def grow_base(self):
        if "struct GrowBox {" not in self.extra:
            self.extra += ["struct GrowBox {", "\titems: [str]", "\tby: {str: str}", "\ts: str", "}",
                           "fn grow_text(i: int) -> str {", "\treturn \"text number \"+str(i)+\" that is long enough\"", "}",
                           "fn grow_long(i: int) -> str {", "\tvar s = grow_text(i)", "\twhile len(s) < 70000 { s += s }", "\treturn s", "}",
                           "fn grow_slow(i: int, n: int) -> str {", "\tvar k = 0", "\tfor j in 0..n { k = (k*7+j)%1000003 }", "\tif k < 0 { return \"\" }", "\treturn grow_text(i)", "}",
                           "fn grow_box(r: int) -> GrowBox {", "\treturn GrowBox { items: [grow_text(r)], by: { \"z\": grow_text(r) }, s: grow_text(r) }", "}",
                           "fn grow_boxes(r: int) -> [GrowBox] {", "\treturn [grow_box(r), grow_box(r+1)]", "}",
                           "fn grow_feed(c: chan[GrowBox], n: int) {", "\tfor r in 0..n { send(c, grow_box(r)) }", "\tclose(c)", "}"]

    def host(self, h, calls, want):
        """Prints the sum of fn h(i: int) -> int, called in some place of the language whose memory ends as a whole:
        a task, a part of `parallel`, a job, an http handler, a timer, or just here. want: what each call gives."""
        where = self.pick(["call", "spawn", "spawn", "for", "lines", "graph", "handler", "timer"])
        if os.environ.get("GEN_NO_C"):  # what the interpreter cannot run; the rest of the program stays the same
            where = {"handler": "spawn", "timer": "for"}.get(where, where)
        self.emit(f"var {h}t = 0")
        if where == "call":
            self.emit(f"for i in 0..{calls} {{ {h}t += {h}(i) }}")
        elif where == "spawn":
            self.emit(f"let {h}ts = map(range(0, {calls}), i => spawn {h}(i))")
            self.emit(f"for t in {h}ts {{ {h}t += wait(t) }}")
        elif where == "for":
            self.emit(f"let {h}out = array({calls}, 0)")
            self.emit(f"parallel for i in 0..{calls} {{ {h}out[i] = {h}(i) }}")
            self.emit(f"{h}t = int(sum({h}out))")
        elif where == "lines":
            calls = 2
            self.emit("parallel {")
            self.emit(f"\tlet {h}x = {h}(0)")
            self.emit(f"\tlet {h}y = {h}(1)")
            self.emit("}")
            self.emit(f"{h}t = {h}x+{h}y")
        elif where == "graph":
            self.extra += [f"fn {h}job(out: [int]) {{", f"\tfor i in 0..{calls} {{ out[0] += {h}(i) }}", "}"]
            self.emit(f"let {h}out = [0]")
            self.emit(f"let {h}g = graph()")
            self.emit(f"job({h}g, () => {h}job({h}out))")
            self.emit(f"run({h}g)")
            self.emit(f"{h}t = {h}out[0]")
        elif where == "handler":
            self.uses.add("http")
            self.extra += [f"fn {h}serve() -> int! {{", f"\tlet server = http.start(0, r => http.text(200, str({h}(1))))?", "\tvar t = 0", f"\tfor i in 0..{calls} {{",
                           "\t\tt += int(http.get(\"http://127.0.0.1:\"+str(server.port)+\"/\")?.body)", "\t}", "\thttp.stop(server)", "\treturn t", "}"]
            self.emit(f"if let got = {h}serve() {{ {h}t = got }}")
        else:
            self.uses.add("jobs")
            self.emit(f"let {h}c: chan[int] = channel({calls})")
            self.emit(f"for i in 0..{calls} {{ jobs.after(0.001, () => send({h}c, {h}(i))) }}")
            self.emit(f"for i in 0..{calls} {{ {h}t += receive({h}c) ?? 0 }}")
        self.emit(f"print({h}t)")
        self.emit(f"if {h}t != {want * calls} {{")
        self.emit("\tprint(\"SELFCHECK failed\")")
        self.emit("}")

    def grow_stmt(self):
        """An array or map that a round of a loop gets from somewhere else (a call, a channel, a task, a lock, a slot, a
        part, `match`, a copy) and then grows in an inner loop, past the size from which memory has a block of its own."""
        if self.lam or self.loops:
            return self.print_stmt()
        self.grow_base()
        h, ri, pick = self.name("grow"), self.r.randint, self.pick
        many, rounds, field = pick([3, 30, 700, 1200]), ri(1, 4), pick(["items", "items", "by", "by", "s"])
        source = pick(["call", "element", "channel", "task", "lock", "slot", "lines", "match", "copy", "outer"])
        pre, get, post = [], [], []
        if source == "call":
            get = ["let b = grow_box(r)"]
        elif source == "element":
            get = ["let b = grow_boxes(r-1)[1]"]
        elif source == "channel":
            pre = ["let c: chan[GrowBox] = channel(2)", f"let feeder = spawn grow_feed(c, {rounds})"]
            post = ["wait(feeder)"]
        elif source == "task":
            get = ["let t = spawn grow_box(r)", "let b = wait(t)"]
        elif source == "lock":
            get = ["let m = mutex(grow_box(r))"]
        elif source == "slot":
            get = ["let slots = map(range(0, 8), i => GrowBox { items: [], by: {}, s: \"\" })", "parallel for i in 0..8 { slots[i] = grow_box(r) }", f"let b = slots[{ri(0, 7)}]"]
        elif source == "lines":
            get = ["parallel {", "\tlet x = grow_box(r)", "\tlet y = grow_box(r)", "\tlet z = grow_box(r)", "}", f"let b = [x, y, z][r%3]"]
        elif source == "match":
            get = [f"let b = match r%2 {{ 0 => grow_box(r), _ => {pick(['grow_box(r)', 'grow_boxes(r-1)[1]'])} }}"]
        elif source == "copy":
            pre, get = ["let first = grow_box(0)"], ["let b = GrowBox { items: copy(first.items), by: copy(first.by), s: grow_text(r) }"]
        else:
            pre = [f"let all = map(range(0, {rounds}), i => grow_box(i))"]
            get = ["let b = all[r]"]
        # its own name for what is in the struct
        own = field != "s" and self.chance(0.6)
        x = "a" if own else f"b.{field}"
        line = {"items": pick([f"push({x}, TEXT)", f"push({x}, TEXT)", f"insert({x}, len({x}), TEXT)"]), "by": f'{x}["k"+str(i)] = TEXT', "s": f"{x} += str(i%10)"}[field]
        fill = [f"for i in 0..{many} {{"] + (["\tlet junk = grow_text(i)"] + ["\t" + line.replace("TEXT", pick(["junk", "grow_text(i)"]))] if self.chance(0.6) else ["\t" + line.replace("TEXT", "grow_text(i)")])
        early = source not in ("channel", "lock") and self.chance(0.2)
        test = {"items": f"len({x}) == {many + 1} && {x}[{many}] == grow_text({many - 1}) && {x}[1] == grow_text(0) && {x}[{many // 2 + 1}] == grow_text({many // 2})",
                "by": f'len({x}) == {many + 1} && {x}["k{many - 1}"] == grow_text({many - 1}) && {x}["k0"] == grow_text(0) && {x}["k{many // 2}"] == grow_text({many // 2})',
                "s": f'len({x}) == len(grow_text(r))+{many} && starts_with({x}, grow_text(r)) && ends_with({x}, "{(many - 1) % 10}")'}[field]
        if early:
            fill.append(f"\tif r == {rounds - 1} && i == {many - 1} && {test} {{ return ok+1 }}")
        body = ([f"let a = b.{field}"] if own else []) + fill + ["}", "let waste = map(range(0, 30), i => grow_text(i*3))", f"if len(waste) == 30 && {test} {{ ok++ }}"]
        if source == "lock":
            cut = len(body) - 2
            body = ["lock m as b {"] + ["\t" + l for l in body[:cut]] + ["}", body[cut], "lock m as b {"] + (["\tlet a = b." + field] if own else []) + ["\t" + body[cut + 1], "}"]
        run = pre + ["var ok = 0"] + ([ "var r = 0-1", "for b in c {", "\tr++"] if source == "channel" else [f"for r in 0..{rounds} {{"]) + ["\t" + l for l in get + body] + ["}"] + post + ["return ok"]
        self.extra += [f"fn {h}(k: int) -> int {{"] + ["\t" + l for l in run] + ["}"]
        self.host(h, ri(1, 4), rounds)

    def parts_stmt(self):
        """Values that parts of `parallel` made, perhaps on other threads, kept in older data by the loop around them."""
        if self.lam or self.loops:
            return self.print_stmt()
        self.grow_base()
        h, ri, pick = self.name("parts"), self.r.randint, self.pick
        rounds, lines, long = pick([2, 5, 40, 200]), ri(2, 4), self.chance(0.15)
        if long:
            rounds = min(rounds, 5)
        names = ["x", "y", "z", "w"][:lines]
        nested = self.chance(0.2)
        text = "grow_long" if long else "grow_text"
        make = (lambda i: f"grow_long({i})") if long else (lambda i, n=pick([0, 300, 2000, 2000]): f"grow_slow({i}, {n})")
        if nested:
            self.extra += [f"fn {h}deep(i: int, d: int) -> str {{", f"\tif d == 0 {{ return {make('i')} }}", "\tparallel {", f"\t\tlet p = {h}deep(i, d-1)", f"\t\tlet q = {h}deep(i, d-1)", "\t}",
                           "\tif len(p) < len(q) { return q }", "\treturn p", "}"]
            make = lambda i, d=ri(1, 3): f"{h}deep({i}, {d})"
        keep, test = [], []
        for k, n in enumerate(names):
            t = f"{text}(r+{k})"
            way = pick(["push", "value", "key", "field", "var", "insert"])
            o = f"old{k}"
            kept = {"push": ([f"let {o}: [str] = []"], f"push({o}, {n})", f"{o}[r] == {t}"), "insert": ([f"let {o}: [str] = []"], f"insert({o}, 0, {n})", f"{o}[{rounds - 1}-r] == {t}"),
                    "value": ([f"let {o}: {{str: str}} = {{}}"], f"{o}[str(r)] = {n}", f"{o}[str(r)] == {t}"), "key": ([f"let {o}: {{str: int}} = {{}}"], f"{o}[{n}] = r", f"{o}[{t}] == r"),
                    "field": ([f"let {o} = grow_box(0)"], f"{o}.s = {n}", f"{o}.s == {text}({rounds - 1}+{k})"), "var": ([f'var {o} = ""'], f"{o} = {n}", f"{o} == {text}({rounds - 1}+{k})")}[way]
            keep.append(kept)
            test.append(kept[2])
        body = (["let junk = grow_text(r)"] if self.chance(0.8) else []) + ["parallel {"] + [f"\tlet {n} = {make(f'r+{k}')}" for k, n in enumerate(names)] + ["}"] + [k[1] for k in keep]
        run = [l for k in keep for l in k[0]] + [f"for r in 0..{rounds} {{"] + ["\t" + l for l in body] + ["}", "let waste = map(range(0, 200), i => grow_text(i*3))", "var ok = 0",
               f"for r in 0..{rounds} {{ if {' && '.join(test)} {{ ok++ }} }}", "if len(waste) == 0 { return 0 }", "return ok"]
        self.extra += [f"fn {h}(k: int) -> int {{"] + ["\t" + l for l in run] + ["}"]
        self.host(h, ri(1, 3), rounds)

    def mixed_stmt(self):
        """A struct that is older than the loop, or made in this round by a part of `parallel`, a slot, a task or here;
        chosen in the loop and grown there."""
        if self.lam or self.loops:
            return self.print_stmt()
        self.grow_base()
        h, ri, pick = self.name("mixed"), self.r.randint, self.pick
        rounds, many, m = ri(2, 12), pick([3, 40, 300, 700]), ri(2, 4)
        old = [r for r in range(rounds) if r % m == 0]
        how = pick(["lines", "lines", "lines", "slot", "task", "here"])
        get = {"lines": ["parallel {", "\tlet x = grow_box(r)", "\tlet y = grow_box(r+1)", "\tlet z = grow_box(r+2)", "}", "let young = [x, y, z][r%3]"],
               "slot": ["let slots = map(range(0, 8), i => GrowBox { items: [], by: {}, s: \"\" })", "parallel for i in 0..8 { slots[i] = grow_box(r+i) }", "let young = slots[r%8]"],
               "task": ["let t = spawn grow_box(r)", "let young = wait(t)"], "here": ["let young = grow_box(r)"]}[how]
        if how == "lines" and self.chance(0.5):
            get[-1] = "let young = x"
        choose = pick([[f"let b = match r%{m} {{ 0 => old, _ => young }}"], ["var b = young", f"if r%{m} == 0 {{ b = old }}"], [f"let b = {h}pick(old, young, r%{m} == 0)"], [f"let b = [young, old][max(0, 1-r%{m})]"]])
        self.extra += [f"fn {h}pick(a: GrowBox, b: GrowBox, first: bool) -> GrowBox {{", "\tif first { return a }", "\treturn b", "}"]
        own = self.chance(0.4)
        a = "a" if own else "b.items"
        body = (["let junk = grow_text(r)"] if self.chance(0.7) else []) + get + choose + (["let a = b.items"] if own else []) + \
            [f"for i in 0..{many} {{", "\tlet more = grow_text(i)", f"\tpush({a}, grow_text(i+r))", *(["\tb.by[str(i%50)] = more"] if self.chance(0.6) else []), "}", "b.s = grow_text(r)"]
        test = [f"if len(old.items) == {1 + many * len(old)} && old.items[0] == grow_text(0) && old.s == grow_text({old[-1]}) {{ ok++ }}"]
        test += [f"for i in 0..{many} {{ if old.items[{1 + many * k}+i] != grow_text(i+{r}) {{ ok-- }} }}" for k, r in list(enumerate(old))[:3]]
        check = ["if len(young.items) != 1 && young.items[len(young.items)-1] != grow_text(" + f"{many - 1}+r) {{ ok -= 1000 }}"]
        run = ["let old = grow_box(0)", "var ok = 0", f"for r in 0..{rounds} {{"] + ["\t" + l for l in body + check] + ["}", "let waste = map(range(0, 300), i => grow_text(i*3))"] + test + ["if len(waste) == 0 { return 0 }", "return ok"]
        self.extra += [f"fn {h}(k: int) -> int {{"] + ["\t" + l for l in run] + ["}"]
        self.host(h, ri(1, 3), 1)

    def rep_base(self):
        if "struct RepSub {" not in self.extra:
            self.extra += ["struct RepSub {", "\tn: int", "\tname: str", "\ttags: [str]", "}",
                           "struct RepAll {", "\ta: RepSub", "\tb: RepSub", "\to: RepSub?", "\titems: [RepSub]", "\tmore: [RepSub]", "\tnames: [str]", "\tat: {str: RepSub}", "\tt: {int: str}", "}",
                           "fn rep_text(i: int) -> str {", "\treturn \"text number \"+str(i)+\" that is long enough\"", "}",
                           "fn rep_sub(i: int) -> RepSub {", "\treturn RepSub { n: i, name: rep_text(i), tags: [rep_text(i+1)] }", "}",
                           "fn rep_bad(x: RepSub) -> int {", "\tif x.name == rep_text(x.n) && len(x.tags) > 0 && x.tags[0] == rep_text(x.n+1) { return 0 }", "\treturn 1", "}",
                           "fn rep_bads(l: [RepSub]) -> int {", "\tvar n = 0", "\tfor x in l { n += rep_bad(x) }", "\treturn n", "}",
                           "fn rep_texts(l: [str]) -> int {", "\tvar n = 0", "\tfor x in l { if !starts_with(x, \"text number\") || !ends_with(x, \"long enough\") { n++ } }", "\treturn n", "}",
                           "fn rep_map(m: {int: str}) -> int {", "\tvar n = 0", "\tfor k in keys(m) { if m[k] != rep_text(k) { n++ } }", "\treturn n", "}",
                           "fn rep_ats(m: {str: RepSub}) -> int {", "\tvar n = 0", "\tfor k in keys(m) { if k != rep_text(m[k].n) { n++ } else { n += rep_bad(m[k]) } }", "\treturn n", "}",
                           "fn rep_look(w: RepAll) -> int {", "\tvar n = rep_bad(w.a)+rep_bad(w.b)+rep_bads(w.items)+rep_bads(w.more)+rep_texts(w.names)+rep_map(w.t)+rep_ats(w.at)", "\tif let x = w.o { n += rep_bad(x) }", "\treturn n", "}",
                           "fn rep_all() -> RepAll {", "\treturn RepAll { a: rep_sub(1), b: rep_sub(2), o: none, items: [rep_sub(3), rep_sub(4), rep_sub(5)], more: [rep_sub(6)], names: [rep_text(1), rep_text(2)], at: {}, t: {} }", "}"]

    def inner_stmt(self):
        """An inner loop replaces values in data older than both loops, while something of the outer round still holds
        the old ones: a variable, a struct, an array, a map, an enum, the array that `for` walks, a binding of `match`
        or `if let`, a text. Read after the inner loop, when nothing may have been freed."""
        if self.lam or self.loops:
            return self.print_stmt()
        self.rep_base()
        if "enum RepHold {" not in self.extra:
            self.extra += ["enum RepHold {", "\tNone", "\tOne(RepSub)", "\tMany([RepSub])", "}", "struct RepBox {", "\tx: RepSub", "\tl: [RepSub]", "\ts: str", "}",
                           "fn rep_hold(e: RepHold) -> int {", "\tmatch e {", "\t\tNone => { return 0 }", "\t\tOne(x) => { return rep_bad(x) }", "\t\tMany(l) => { return rep_bads(l) }", "\t}", "}"]
        h, ri, pick = self.name("inner"), self.r.randint, self.pick
        lit = lambda n: f"RepSub {{ n: {n}, name: rep_text({n}), tags: [rep_text({n}+1)] }}"
        many, steps, rounds = pick([1, 3, 20, 130, 700]), ri(2, 12), ri(2, 12)
        # what the inner loop replaces
        puts = {"a": [f"w.a = {lit('r+j')}"], "items": ["w.items = []", f"for i in 0..{many} {{ push(w.items, {lit('i+r+j')}) }}"], "item": [f"w.items[j%len(w.items)] = {lit('r+j+7')}"],
                "names": ["w.names = []", f"for i in 0..{many} {{ push(w.names, rep_text(i+j)) }}"], "name": ["w.names[j%len(w.names)] = rep_text(r+j+8)"],
                "t": ["w.t = {}", f"for i in 0..{many} {{ w.t[i+j] = rep_text(i+j) }}"], "at": ["w.at = {}", f"for i in 0..{many} {{ w.at[rep_text(i+j)] = {lit('i+j')} }}"], "o": [f"w.o = {lit('r+j+9')}"]}
        what = self.r.sample(list(puts), ri(1, 4))
        inner = [l for k in what for l in puts[k]]
        if self.chance(0.5):
            inner.insert(0, "let junk = map(range(0, 9), i => rep_text(i*j))")
        if self.chance(0.4):  # the old value of the step, too
            inner = ["let y = w.items"] + inner + ["bad += rep_bads(y)"]
        if self.chance(0.2):
            inner.append(f"if j == {ri(0, steps - 1)} {{ {pick(['break', 'continue'])} }}")
        # what the outer round holds meanwhile: (before the inner loop, after it), or lines around the loop
        hold = [(["let q = w.a"], ["bad += rep_bad(q)"]), (["let q = w.items"], ["bad += rep_bads(q)"]), (["let q = w.names"], ["bad += rep_texts(q)"]), (["let q = w.t"], ["bad += rep_map(q)"]),
                (["let q = w.at"], ["bad += rep_ats(q)"]), (["let q = w.items[0]"], ["bad += rep_bad(q)"]), (["let q = w.names[0]"], ["bad += rep_texts([q])"]), (["let q = str(w.names[0])"], ["bad += rep_texts([q])"]),
                (["let q = w.a.name"], ["bad += rep_texts([q])"]), (["let q = w.a.tags"], ["bad += rep_texts(q)"]), (["let q = [w.a, w.items[0]]"], ["bad += rep_bads(q)"]),
                (["let q = RepBox { x: w.a, l: w.items, s: w.names[0] }"], ["bad += rep_bad(q.x)+rep_bads(q.l)+rep_texts([q.s])"]), (['let q = { "k": w.a, "l": w.items[0] }'], ['bad += rep_bad(q["k"])+rep_bad(q["l"])']),
                (["let q = RepHold.One(w.a)"], ["bad += rep_hold(q)"]), (["let q = RepHold.Many(w.items)"], ["bad += rep_hold(q)"]), (["let q = w.o"], ["if let x = q { bad += rep_bad(x) }"]),
                (["let q = filter(w.items, x => x.n >= 0)"], ["bad += rep_bads(q)"]), (["let q = keys(w.at)"], ["bad += rep_texts(q)"]), (["let q: fn() -> RepSub = () => w.a"], ["bad += rep_bad(q())"]),
                (["let a = w.a", "let q: fn() -> RepSub = () => a"], ["bad += rep_bad(q())"]), (["var q = w.a", "if r%2 == 0 { q = w.items[0] }"], ["bad += rep_bad(q)"]), ([], [])]
        loop = [f"for j in 0..{steps} {{"] + ["\t" + l for l in inner] + ["}"]
        if self.chance(0.65):
            before, after = pick(hold)
            body = before + loop + after
        else:
            tab = ["\t" + l for l in loop]
            body = pick([["for q in w.items {"] + tab + ["\tbad += rep_bad(q)", "\tif len(w.items) > 50 { break }", "}"], ["for q in w.names {"] + tab + ["\tbad += rep_texts([q])", "\tif len(w.names) > 50 { break }", "}"],
                         ["if let q = w.o {"] + tab + ["\tbad += rep_bad(q)", "}"], ["for k in keys(w.at) {"] + tab + ["\tbad += rep_texts([k])", "\tbreak", "}"],
                         ["let e = RepHold.One(w.a)", "match e {", "\tOne(q) => {"] + ["\t" + l for l in tab] + ["\t\tbad += rep_bad(q)", "\t}", "\t_ => {}", "}"]])
        if self.chance(0.3):
            body.append(f"w.b = {lit('r+3')}")
        if self.chance(0.2):  # one more loop around
            body = ["for z in 0..3 {"] + ["\t" + l for l in body] + ["}"]
        self.extra += [f"fn {h}(k: int) -> int {{", "\tlet w = rep_all()", "\tvar bad = k-k", f"\tfor r in 0..{rounds} {{"] + ["\t\t" + l for l in body] + ["\t}", "\tlet waste = map(range(0, 500), i => rep_text(i))", "\treturn bad+rep_look(w)+rep_texts(waste)", "}"]
        self.host(h, ri(1, 3), 0)

    def replace_stmt(self):
        """Rounds that replace values in older data, small and large ones, and go on with the old value: read it, change
        it, grow it, keep it outside of the loop, return it. Each value tells whether it is whole."""
        if self.lam or self.loops:
            return self.print_stmt()
        h, ri, pick = self.name("rep"), self.r.randint, self.pick
        self.rep_base()
        lit = lambda n: f"RepSub {{ n: {n}, name: rep_text({n}), tags: [rep_text({n}+1)] }}"
        many = lambda: pick([2, 3, 20, 130, 700])
        fill = {"items": lambda v, n, k: f"for i in 0..{n} {{ push({v}, {lit(f'i+r+{k}')}) }}", "names": lambda v, n, k: f"for i in 0..{n} {{ push({v}, rep_text(i+r+{k})) }}",
                "t": lambda v, n, k: f"for i in 0..{n} {{ {v}[i+{k}] = rep_text(i+{k}) }}", "at": lambda v, n, k: f"for i in 0..{n} {{ {v}[rep_text(i+{k})] = {lit(f'i+{k}')} }}"}
        test = {"items": "rep_bads", "names": "rep_texts", "t": "rep_map", "at": "rep_ats", "a": "rep_bad"}
        before, body, after, late, count = [], [], [], [], 0
        for _ in range(ri(1, 4)):
            count += 1
            x, f = f"x{count}", pick(["a", "a", "items", "items", "names", "t", "at"])
            empty = {"items": "[]", "names": "[]", "t": "{}", "at": "{}"}
            if self.chance(0.15) and f in ("a", "items", "names"):  # an outer variable takes it now and then
                before.append(f"var {x} = w.{f}")
                body += [f"if r%{ri(2, 7)} == {ri(0, 1)} {{ {x} = w.{f} }}"]
            else:
                body.append(f"let {x} = w.{f}")
            body += [f"w.a = {lit(f'r+{ri(0, 9)}')}"] if f == "a" else [f"w.{f} = {empty[f]}", fill[f](f"w.{f}", many(), ri(0, 9))]
            if self.chance(0.4):  # change the old value
                body.append({"a": pick([f"{x}.name = rep_text({x}.n)", f"{x}.tags = [rep_text({x}.n+1), rep_text(r)]", f"for i in 0..{many()} {{ push({x}.tags, rep_text(i)) }}"]),
                             "items": pick([f"if len({x}) > 1 {{ {x}[1] = {lit('r+2')} }}", fill["items"](x, many(), 3)]), "names": pick([f"if len({x}) > 1 {{ {x}[0] = rep_text(r) }}", fill["names"](x, many(), 4)]),
                             "t": fill["t"](x, many(), 5), "at": fill["at"](x, many(), 6)}[f])
            (late if self.chance(0.7) else body).append(f"bad += {test[f]}({x})")
        body += self.r.sample([f"w.b = {lit('r+3')}", f"w.o = {lit('r+4')}", "w.b = w.a", "w.o = w.b", f"if len(w.items) > 0 {{ w.items[r%len(w.items)] = {lit('r+5')} }}", "if len(w.names) > 0 { w.names[0] = rep_text(r+6) }",
                              "if len(w.items) > 0 { push(w.more, w.items[0]) }", "let junk = map(range(0, 9), i => rep_text(i*r))", f"for j in 0..3 {{ w.b = {lit('r+j')} }}"], ri(1, 4))
        if self.chance(0.2):
            late.insert(0, f"if r%{ri(2, 4)} == 1 {{ continue }}")
        if self.chance(0.2):
            late.append(f"if r == {ri(1, 12)} {{ {pick(['break', 'return bad+rep_look(w)'])} }}")
        rounds = pick([2, 5, 20, 40])
        if self.chance(0.35):  # in an inner loop; the outer round may hold what the inner loop replaces
            f, n = pick(["items", "names", "t", "at"]), many()
            hold = self.chance(0.6)
            inner = [f"let y = w.{f}", f"w.{f} = {empty[f]}", fill[f](f"w.{f}", n, "j"), f"bad += {test[f]}(y)"]
            body += ([f"let held = w.{f}"] if hold else []) + [f"for j in 0..{ri(2, 6)} {{"] + ["\t" + l for l in inner] + (["\tif j == 2 { break }"] if self.chance(0.3) else []) + ["}"]
            late += [f"bad += {test[f]}(held)"] if hold else []
        self.extra += [f"fn {h}(k: int) -> int {{", "\tlet w = rep_all()", "\tvar bad = k-k"] + ["\t" + l for l in before] + [f"\tfor r in 0..{rounds} {{"] + ["\t\t" + l for l in body + late] + ["\t}", "\tlet waste = map(range(0, 500), i => rep_text(i))", "\treturn bad+rep_look(w)+rep_texts(waste)", "}"]
        self.host(h, ri(1, 3), 0)

    def move_stmt(self):
        """Values that a call makes go into older data: at once or through a local, which the round uses and changes before
        and after the store and after the place got another value; stored twice or only in an `if`, with parts of them
        in other places; from functions that return a parameter, a part of it or one array twice, and from `map` and
        `array` with items that share data. Each value tells whether it is whole."""
        if self.lam or self.loops:
            return self.print_stmt()
        self.rep_base()
        if "struct RepPair {" not in self.extra:
            self.extra += ["struct RepPair {", "\tx: [RepSub]", "\ty: [RepSub]", "}", "fn rep_same(l: [RepSub]) -> [RepSub] { return l }", "fn rep_one(l: [RepSub], i: int) -> RepSub { return l[i%len(l)] }",
                           "fn rep_either(l: [RepSub], i: int) -> [RepSub] {", "\tif i%2 == 0 { return l }", "\treturn [rep_sub(i), l[0]]", "}",
                           "fn rep_make(n: int, k: int) -> [RepSub] {", "\tlet l: [RepSub] = []", "\tfor i in 0..n { push(l, rep_sub(i+k)) }", "\treturn l", "}",
                           "fn rep_pair(l: [RepSub]) -> RepPair { return RepPair { x: l, y: l } }", "fn rep_new_pair(n: int) -> RepPair {", "\tlet l = rep_make(n, n)", "\treturn RepPair { x: l, y: l }", "}",
                           "fn rep_lines(l: [str]) -> [str] { return l }", "fn rep_names(n: int, k: int) -> [str] { return map(range(0, n), i => rep_text(i+k)) }",
                           "fn rep_put(w: RepAll, l: [RepSub]) { w.items = l }", "fn rep_dict(k: int) -> {int: str} { return {k: rep_text(k), k+1: rep_text(k+1)} }"]
        ri, pick, chance = self.r.randint, self.pick, self.chance
        h = self.name("move")
        many = lambda: pick([1, 2, 3, 20, 130, 700])
        made, count, body, late, before = [], 0, [], [], []

        def maker(f):
            n, k = many(), ri(0, 9)
            subs = [f"map(range(0, {n}), i => rep_sub(i+r+{k}))", "copy(w.items)", "copy(w.more)", "w.items[0..]", "w.items[0..1]", "slice(w.items, 0, len(w.items))", "filter(w.items, x => x.n%3 != 7)",
                    f"g_repeat({n}, rep_sub(r+{k}))", f"g_repeat({n}, w.a)", f"map(range(0, {n}), i => w.a)", f"map(w.items, x => x)", f"map(w.items, x => RepSub {{ n: x.n, name: x.name, tags: x.tags }})",
                    f"rep_make({n}, r+{k})", "rep_same(w.items)", "rep_same(w.more)", f"rep_same(rep_make({n}, r))", "rep_either(w.items, r)", f"rep_either(rep_make({n}, r), r)", "rep_pair(w.items).x", f"rep_new_pair({n}).y",
                    f"[rep_sub(r+{k}), w.a]", "[rep_one(w.items, r), rep_one(w.items, r+1)]", f"rep_same([rep_sub(r), rep_sub(r+{k})])"]
            subs += [f"rep_same({o})" for o, g in made if g == "items"] + [f"map({o}, x => x)" for o, g in made if g == "items"]
            lines = [f"array({n}, rep_text(r+{k}))", f"map(range(0, {n}), i => rep_text(i+r))", f"map(range(0, {n}), i => w.names[0])", "copy(w.names)", "w.names[0..1]", "filter(w.names, x => len(x) > 3)", "map(w.items, x => x.name)",
                     f"rep_names({n}, r+{k})", "rep_lines(w.names)", "rep_lines([rep_text(r), w.a.name])", 'map(split(join(w.names, ";"), ";"), x => x)', "rep_lines(copy(w.a.tags))", "copy(w.a.tags)"]
            dicts = [f"{{r: rep_text(r), r+{k + 1}: rep_text(r+{k + 1})}}", "copy(w.t)", f"rep_dict(r+{k})"]
            ats = ["{rep_text(r): rep_sub(r)}", "copy(w.at)", "{w.a.name: w.a}"]
            return pick({"items": subs, "names": lines, "t": dicts, "at": ats, "a": [f"rep_sub(r+{k})", "rep_one(w.items, r)", f"rep_one(rep_make({n}, r), r)", "RepSub { n: w.b.n, name: w.b.name, tags: copy(w.b.tags) }"]}[f])

        def change(x, f):
            return {"items": pick([f"push({x}, rep_sub(r+1))", f"{x}[0] = rep_sub(r+2)", f"{x}[0].tags = [rep_text({x}[0].n+1)]", f"for i in 0..{many()} {{ push({x}, rep_sub(i)) }}", f"pop({x})\npush({x}, w.a)", f"push({x}, {x}[0])", f"reverse({x})"]),
                    "names": pick([f"push({x}, rep_text(r+1))", f"{x}[0] = rep_text(r+2)", f"for i in 0..{many()} {{ push({x}, rep_text(i)) }}", f"sort({x})"]),
                    "t": pick([f"{x}[r+5] = rep_text(r+5)", f"for i in 0..{many()} {{ {x}[i] = rep_text(i) }}", f"remove({x}, r)"]), "at": f"{x}[rep_text(r+6)] = rep_sub(r+6)",
                    "a": pick([f"push({x}.tags, rep_text(r))", f"{x}.tags = copy({x}.tags)", f"{x}.name = rep_text({x}.n)"])}[f].split("\n")

        test = {"items": "rep_bads", "names": "rep_texts", "t": "rep_map", "at": "rep_ats", "a": "rep_bad"}
        for _ in range(ri(1, 3)):
            f = pick(["items", "items", "items", "names", "names", "t", "at", "a"])
            if chance(0.25):
                body.append(f"w.{f} = {maker(f)}")
                continue
            count += 1
            x = f"b{count}"
            if chance(0.12):
                before.append(f"var {x} = w.{f}")
                body.append(f"{x} = {maker(f)}")
            else:
                body.append(f"let {x} = {maker(f)}")
            if chance(0.35):
                body += change(x, f)
            place = {"items": ["w.items", "w.items", "w.more"], "a": ["w.a", "w.b", "w.items[r%len(w.items)]", "w.o"]}.get(f, [f"w.{f}"])
            stores = [f"{q} = {x}" for q in self.r.sample(place, min(len(place), pick([1, 1, 2])))]
            if f == "items" and chance(0.2):
                stores[0] = f"rep_put(w, {x})"
            if chance(0.25):
                stores[-1] = f"if r%{ri(2, 3)} == 0 {{ {stores[-1]} }}"
            body += stores
            part = {"items": [f"w.a = {x}[0]", f"w.items[0] = {x}[len({x})-1]", f"w.names[0] = {x}[0].name", f"w.names = copy({x}[0].tags)", f"w.more = {x}[0..1]", f"w.o = {x}[0]", f"w.at[{x}[0].name] = {x}[0]"],
                    "names": [f"w.names[0] = {x}[len({x})-1]", f"w.more = [RepSub {{ n: r, name: rep_text(r), tags: [rep_text(r+1), {x}[0]] }}]"], "a": [f"w.names = copy({x}.tags)", f"w.items = [{x}, {x}]"], "t": [], "at": []}[f]
            if part and chance(0.4):
                body.append(pick(part))
            if chance(0.4):
                body += change(x, f)
            if chance(0.5):  # the place gets another value while the local goes on
                body.append(f"w.{f} = {maker(f)}")
                if chance(0.4):
                    body += change(x, f)
            if chance(0.75):
                (late if chance(0.6) else body).append(f"bad += {test[f]}({x})")
            if f in ("items", "names"):
                made.append((x, f))
        for f in ("items", "names", "more"):  # no place may be empty in the next round
            late.append(f"if len(w.{f}) == 0 || len(w.{f}) > 5000 {{ w.{f} = [{'rep_text(r)' if f == 'names' else 'rep_sub(r)'}] }}")
        late.insert(0, "let junk = map(range(0, 9), i => rep_text(i*r))") if chance(0.5) else None
        if chance(0.2):
            late.append(f"if r == {ri(1, 12)} {{ {pick(['break', 'return bad+rep_look(w)'])} }}")
        self.extra += [f"fn {h}(k: int) -> int {{", "\tlet w = rep_all()", "\tvar bad = k-k"] + ["\t" + l for l in before] + [f"\tfor r in 0..{pick([2, 5, 20, 40])} {{"] + ["\t\t" + l for l in body + late]
        self.extra += ["\t}", "\tlet waste = map(range(0, 500), i => rep_text(i))", "\treturn bad+rep_look(w)+rep_texts(waste)", "}"]
        self.host(h, ri(1, 3), 0)

    def hold_helpers(self):
        if "struct HoldRec {" not in self.extra:
            self.extra += ['fn hold_text(i: int) -> str { return "text number "+str(i)+" that is long enough" }',
                           "fn hold_big(i: int, n: int) -> [str] { return map(range(0, n), j => hold_text(i+j)) }",
                           "fn hold_same(b: [str]) -> [str] { return b }",
                           "struct HoldRec {", "\tn: int", "\ta: [str]", "}", "enum HoldEnum {", "\tNothing", "\tOne([str])", "}",
                           "struct HoldBox {", "\tr: HoldRec", "\tall: [[str]]", "}",
                           "fn hold_wrap(b: [str]) -> [[str]] { return [b] }",
                           "fn hold_sum(b: [str]) -> long {", "\tvar t: long = 0", "\tfor j in 0..len(b) {", '\t\tlet p = split(b[j], " ")',
                           "\t\tif len(p) != 7 || b[j] != hold_text(int(p[2])) { return long(-1000000000) }", "\t\tt += long(int(p[2]))*(j%97+1)", "\t}", "\treturn t", "}",
                           "fn hold_sums(b: [[str]]) -> long {", "\tvar t: long = 0", "\tfor j in 0..len(b) { t += hold_sum(b[j])*(j+1) }", "\treturn t", "}",
                           "fn hold_enum(e: HoldEnum) -> long {", "\treturn match e {", "\t\tNothing => long(0)", "\t\tOne(a) => hold_sum(a)", "\t}", "}"]

    def lines_stmt(self):
        """As hold_stmt, with two lists that lines of `parallel { }` or tasks make, also stored without another name."""
        self.hold_stmt(True)

    def hold_stmt(self, lines=False):
        """A round makes a list, then other new values that hold it (array, struct, enum, and a third one that holds
        these), and stores several of them into older data in any order. Python keeps the same references, so it knows the
        end. A quarter of the programs fills the list in hundreds of parts of `parallel for` and leaves much garbage."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        self.hold_helpers()
        h, many, rounds = self.name("hold"), chance(0.25), pick([3, 10, 20, 40])
        n = pick([300, 800, 2000]) if many else pick([1, 2, 5, 30, 60])
        a, c = pick([1, 10, 100]), ri(1, 900)
        e, ev = f"k*{a}+{c}", lambda k: k*a+c
        older = ["let r1: [[str]] = array(3, [])", "let r2: [[[str]]] = array(5, [])", "let r3 = map(range(0, 4), i => HoldRec { n: i, a: [] })",
                 "let r4: [HoldEnum] = array(3, Nothing)", "let r5: [[[[str]]]] = array(4, [])", "let r6: {int: [str]} = {}", "for i in 0..3 { r6[i] = [] }",
                 "let r7 = map(range(0, 2), i => HoldBox { r: HoldRec { n: i, a: [] }, all: [] })"]
        M = {"r1": [[] for _ in range(3)], "r2": [[] for _ in range(5)], "r3": [[] for _ in range(4)], "r4": [[] for _ in range(3)],
             "r5": [[] for _ in range(4)], "r6": [[] for _ in range(3)], "r7": [([], []) for _ in range(2)]}
        made = "slots" if many else pick(["literal", "call", "pop", "map", "slots"])
        q = []
        if made == "pop":
            older += ["let q: [[str]] = []", f"for i in 0..{rounds} {{ push(q, hold_big(i*7+{c}, {n})) }}"]
            q = [[i*7+c+j for j in range(n)] for i in range(rounds)]
        lit = ri(1, 3)
        body = {"literal": ["let b = ["+", ".join(f"hold_text({e}+{i})" for i in range(lit))+"]"], "call": [f"let b = hold_big({e}, {n})"], "pop": ["let b = pop(q)"],
                "map": [f"let b = map(range(0, {n}), j => hold_text({e}+j))"],
                "slots": [f'let b = array({n}, "")', f"parallel for j in 0..{n} {{ b[j] = hold_text({e}+j) }}"]}[made]
        if lines:
            made, n = "lines", min(n, 60)
            body = pick([["parallel {", f"\tlet b = hold_big({e}, {n})", f"\tlet c = hold_big({e}+1, {n})", "}"]]*3 +
                        [[f"let bt = spawn hold_big({e}, {n})", f"let ct = spawn hold_big({e}+1, {n})", "let b = wait(bt)", "let c = wait(ct)"]])
        grow = chance(0.2)
        if grow:
            body.append(f"push(b, hold_text({e}))")
        # new values: name -> (kind, what Python knows of it, from b)
        vals = {"b": ("list", lambda b: b)}
        if lines:
            vals["c"] = ("list", lambda b: b.other)
        for i in range(ri(0 if lines else 1, 3)):
            x = f"o{i}"
            src = pick([v for v in vals if vals[v][0] == "list"])
            f = vals[src][1]
            kind = pick(["lists", "lists", "two", "call", "rec", "enum", "deep", "box", "list", "same"])
            if kind in ("lists", "call"):
                body.append(f"let {x} = "+(f"[{src}]" if kind == "lists" else f"hold_wrap({src})"))
                vals[x] = ("lists", lambda b, f=f: [f(b)])
            elif kind == "two":
                body.append(f"let {x} = [{src}, {src}]")
                vals[x] = ("lists", lambda b, f=f: [f(b), f(b)])
            elif kind == "rec":
                body.append(f"let {x} = HoldRec {{ n: k, a: {src} }}")
                vals[x] = ("rec", f)
            elif kind == "enum":
                body.append(f"let {x} = HoldEnum.One({src})")
                vals[x] = ("enum", f)
            elif kind == "deep":  # a third new value holds the one in between
                body += [f"let {x}i = [{src}]", f"let {x} = [{x}i]"]
                vals[x] = ("deep", lambda b, f=f: [[f(b)]])
            elif kind == "box":
                body += [f"let {x}i = HoldRec {{ n: k, a: {src} }}", f"let {x} = HoldBox {{ r: {x}i, all: [{src}] }}"]
                vals[x] = ("box", lambda b, f=f: (f(b), [f(b)]))
            elif kind == "same":
                body.append(f"let {x} = hold_same({src})")
                vals[x] = ("list", f)
            else:  # the list, taken out of a holder again
                body += [f"let {x}i = [{src}]", f"let {x} = {x}i[0]"]
                vals[x] = ("list", f)
        stores = []
        for v in vals:
            for _ in range(pick([1, 1, 2]) if v != "b" else pick([0, 1, 1, 1, 2])):
                kind, f = vals[v]
                at, also = ri(0, 4), pick([0, 0, 0, 2, 3])
                r = {"list": pick(["r1", "r1", "r6"]), "lists": "r2", "rec": pick(["r3", "r3", "r1"]), "enum": "r4", "deep": "r5", "box": pick(["r7", "r7", "r3", "r2"])}[kind]
                val, g = v, f
                if kind == "rec" and r == "r1":
                    val = v+".a"
                if kind == "box" and r == "r3":
                    val, g = v+".r", lambda b, f=f: f(b)[0]
                if kind == "box" and r == "r2":
                    val, g = v+".all", lambda b, f=f: f(b)[1]
                m = len(M[r])
                line = f"{r}[(k+{at})%{m}] = {val}"
                stores.append((f"if k%{also} == 1 {{ {line} }}" if also else line, r, at, m, also, g))
        for _ in range(ri(1, 3) if lines else 0):  # stored as they are, or in a new value without a name
            at, also, x = ri(0, 4), pick([0, 0, 0, 2, 3]), pick(["b", "c"])
            f = vals[x][1]
            r, val, g = pick([("r1", x, f), ("r2", "[b, c]", lambda b: [b, b.other]), ("r2", "[b, c]", lambda b: [b, b.other]), ("r2", f"[{x}]", lambda b, f=f: [f(b)]), ("r3", f"HoldRec {{ n: k, a: {x} }}", f),
                              ("r4", f"HoldEnum.One({x})", f), ("r5", "[[b], [c]]", lambda b: [[b], [b.other]]), ("r6", x, f), ("r7", "HoldBox { r: HoldRec { n: k, a: b }, all: [c, b] }", lambda b: (b, [b.other, b]))])
            m = len(M[r])
            line = f"{r}[(k+{at})%{m}] = {val}"
            stores.append((f"if k%{also} == 1 {{ {line} }}" if also else line, r, at, m, also, g))
        if lines and chance(0.6):  # every value is used once: only then may its store take it over
            e1, e2 = ri(0, 4), ri(0, 4)
            stores = pick([
                [(f"r6[(k+{e1})%3] = b", "r6", e1, 3, 0, lambda b: b), (f"r1[(k+{e2})%3] = c", "r1", e2, 3, 0, lambda b: b.other)],
                [(f"r2[(k+{e1})%{len(M['r2'])}] = [b, c]", "r2", e1, len(M["r2"]), 0, lambda b: [b, b.other])],
                [(f"r4[(k+{e1})%{len(M['r4'])}] = HoldEnum.One(c)", "r4", e1, len(M["r4"]), 0, lambda b: b.other), (f"r3[(k+{e2})%{len(M['r3'])}] = HoldRec {{ n: k, a: b }}", "r3", e2, len(M["r3"]), 0, lambda b: b)],
                [(f"r5[(k+{e1})%{len(M['r5'])}] = [[c], [b]]", "r5", e1, len(M["r5"]), 0, lambda b: [[b.other], [b]])],
            ])
        self.r.shuffle(stores)
        waste = f"let junk = hold_big(k*7, {max(40, n)})"
        for i, s in enumerate(stores):
            body.append(s[0])
            if many and chance(0.5):
                body.append(waste.replace("junk", f"junk{i}"))
        body += [waste, "s += len(junk)"]
        for k in range(rounds):
            b = q.pop() if made == "pop" else [ev(k)+j for j in range(lit if made == "literal" else n)]
            if lines:
                b = HoldList(b)
                b.other = [v+1 for v in b]
            if grow:
                b.append(ev(k))
            for _, r, at, m, also, g in stores:
                if not also or k%also == 1:
                    M[r][(k+at)%m] = g(b)
        one = lambda b: sum(v*(j%97+1) for j, v in enumerate(b))
        more = lambda l: sum(one(b)*(j+1) for j, b in enumerate(l))
        want = sum((i+1)*one(b) for r in ("r1", "r3", "r4", "r6") for i, b in enumerate(M[r]))
        want += sum((i+1)*more(l) for i, l in enumerate(M["r2"])) + sum((i+1)*sum(more(x) for x in l) for i, l in enumerate(M["r5"]))
        want += sum((i+1)*(one(x)+more(l)) for i, (x, l) in enumerate(M["r7"]))
        self.extra += [f"fn {h}(i: int) -> int {{"]+["\t"+l for l in older]+["\tvar s = 0", f"\tfor k in 0..{rounds} {{"]+["\t\t"+l for l in body]+["\t}",
                       "\tlet last = hold_big(i, 300)", "\tvar t: long = 0",
                       "\tfor j in 0..3 { t += (hold_sum(r1[j])+hold_enum(r4[j])+hold_sum(r6[j]))*(j+1) }", "\tfor j in 0..5 { t += hold_sums(r2[j])*(j+1) }",
                       "\tfor j in 0..4 {", "\t\tt += hold_sum(r3[j].a)*(j+1)", "\t\tfor x in r5[j] { t += hold_sums(x)*(j+1) }", "\t}",
                       "\tfor j in 0..2 { t += (hold_sum(r7[j].r.a)+hold_sums(r7[j].all))*(j+1) }",
                       f"\treturn match t == ((long({want >> 30})<<30) | long({want & ((1 << 30)-1)})) && len(last) == 300 && s == {rounds*max(40, n)} {{ true => 0, false => 1 }}", "}"]
        self.host(h, ri(1, 3), 0)

    def named_stmt(self):
        """Loops that make values with a name (`let b = ..`), change them, read texts out of them and store each once, as it
        is or in a literal, into older data; with parts of older data in them, names of older values that stay, `continue`
        before the store, and other loops of the same types, some with a use that is not so plain. Every line is also run
        by Python, which keeps the same references, so the end is known."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        self.hold_helpers()
        if "struct NamedRec {" not in self.extra:
            self.extra += ["struct NamedRec {", "\tn: int", "\ts: str", "\txs: [str]", "\tkids: [[str]]", "\tm: {int: [str]}", "}", "struct NamedTop {", "\ta: [str]", "\tl: [[str]]", "\tr: NamedRec", "}",
                           "fn named_rec(i: int) -> NamedRec { return NamedRec { n: i, s: hold_text(i), xs: hold_big(i, 2), kids: [hold_big(i+1, 2), hold_big(i+2, 3)], m: {0: hold_big(i+3, 2), 1: hold_big(i+4, 2)} } }",
                           "fn named_two(i: int) -> [[str]] { return [hold_big(i, 3), hold_big(i+1, 2)] }", "fn named_map(i: int) -> {int: [str]} { return {0: hold_big(i, 2), 1: hold_big(i+5, 2)} }",
                           "fn named_look(b: [str]) -> int { return len(b)+len(b[0]) }",
                           "fn named_sum(r: NamedRec) -> long { return long(r.n)+hold_sum([r.s])*3+hold_sum(r.xs)*5+hold_sums(r.kids)*7+hold_sum(r.m[0])*11+hold_sum(r.m[1])*13 }"]
        # A line is a text, or (head, head in Python, lines). ⟦x≔1⟧ is the body of a struct literal.
        e = pick(["k", "k*3", "k*10+i", "k+i*50"])
        num = lambda: f"{e}+{ri(1, 99)}"
        # what a program does besides the plain forms: at most two things, for each one can make a loop free nothing
        ways = ["parts", "texts", "pop", "next", "names", "was", "more", "other", "inner", "words", "first", "twice", "twice", "calls"]
        on = {pick(ways) for _ in range(pick([0, 1, 2, 2, 3]))}
        if os.environ.get("NAMED_WAYS") is not None:
            on = set(os.environ["NAMED_WAYS"].split(","))
        has = lambda way, p: way in on and chance(p)
        olds = {"L": ["r1[%d]", "r2[%d][1]", "r3[%d].xs", "r4[%d]", "top.a"], "LL": ["r2[%d]", "r3[%d].kids", "top.l"], "R": ["r3[%d]", "top.r"], "M": ["r5[%d]", "r3[%d].m"]}

        def old(t):
            x = pick(olds[t])
            x = x % ri(0, 2) if "%" in x else x
            return x.replace("[0]", f"[(k+{ri(0, 4)})%3]", 1) if chance(0.5) else x

        def text(named=()):
            near = [x for t, x in named if t == "L"]
            return f"{pick(near)}[{ri(0, 1)}]" if near and has("texts", 0.5) else f"{old('L')}[{ri(0, 1)}]" if has("texts", 0.3) else f"hold_text({num()})"

        def new(t, depth=0, share=0.25):
            if depth and has("parts", share):
                return old(t)
            part = lambda u: new(u, depth+1, share)
            if t == "L":
                return pick([lambda: f"hold_big({num()}, {pick([2, 3, 40])})", lambda: f"[{text()}, {text()}]"])()
            if t == "LL":
                return pick([lambda: f"named_two({num()})"]*has("calls", 0.3)+[lambda: f"[{part('L')}, {part('L')}]"])()
            if t == "M":
                return pick([lambda: f"named_map({num()})"]*has("calls", 0.3)+[lambda: "{0: "+part("L")+", 1: "+part("L")+"}"])()
            return pick([lambda: f"named_rec({num()})"]*has("calls", 0.3)+[lambda: f"NamedRec ⟦n≔{num()}, s≔{text()}, xs≔{part('L')}, kids≔{part('LL')}, m≔{part('M')}⟧"])()

        def change(t, b, named, plain=True):
            """a change of b, or a look at it"""
            part = lambda u: new(u, 1, 0.35)
            v = self.name("n")
            if t == "L":
                return pick([f"{b}[{ri(0, 1)}] = {text(named)}", f"push({b}, {text(named)})", f"s += len({b})", f's += len(join({b}, ","))', f"s += len({b}[1])", *([f"last = {b}[{ri(0, 1)}]", f"push(words, {b}[0])", f"words[0] = {b}[1]"] if "words" in on else [])])
            if t == "LL":
                return pick([f"{b}[{ri(0, 1)}] = {part('L')}", f"push({b}, {part('L')})", f"push({b}[0], {text(named)})", f"{b}[1][0] = {text(named)}", f"s += len({b}[0])"] + ([f"last = {b}[1][1]"] if "words" in on else []))
            if t == "M":
                return pick([f"{b}[{ri(0, 2)}] = {part('L')}", f"push({b}[1], {text(named)})", f"{b}[0][1] = {text(named)}", f"s += len({b})"] + ([f"last = {b}[0][0]"] if "words" in on else []))
            return pick([f"{b}.n = {num()}", f"{b}.s = {text(named)}", f"{b}.xs = {part('L')}", f"{b}.kids = {part('LL')}", f"{b}.kids[1] = {part('L')}", f"{b}.m[1] = {part('L')}", f"push({b}.kids, {part('L')})", f"push({b}.xs, {text(named)})",
                         f"s += len({b}.s)+{b}.n%7"]+([f"last = {b}.s", f"words[1] = {b}.s"] if "words" in on else []))

        def store(t, x):
            at = f"(k+{ri(0, 4)})%3" if chance(0.8) else str(ri(0, 2))
            o = lambda u: {"L": lambda: f"[{text()}, {text()}]", "LL": lambda: f"[[{text()}, {text()}], [{text()}, {text()}]]", "M": lambda: f"{{0: [{text()}, {text()}], 1: [{text()}, {text()}]}}"}[u]() if chance(0.8) else new(u, 1, 0.2)
            return pick({
                "L": [f"r1[{at}] = {x}", f"r4[{at}] = {x}", f"r3[{at}].xs = {x}", f"r2[{at}][{ri(0, 1)}] = {x}", f"top.a = {x}", f"push(rows, {x})", f"r2[{at}] = [{x}, {o('L')}]", f"r2[{at}] = [{o('L')}, {x}]", f"r5[{at}][{ri(0, 1)}] = {x}",
                      f"r5[{at}] = {{0: {x}, 1: {o('L')}}}", f"top.r.m[{ri(0, 1)}] = {x}", f"r3[{at}] = NamedRec ⟦n≔k, s≔{text()}, xs≔{x}, kids≔{o('LL')}, m≔{o('M')}⟧"],
                "LL": [f"r2[{at}] = {x}", f"r3[{at}].kids = {x}", f"top.l = {x}", f"r3[{at}] = NamedRec ⟦n≔k, s≔{text()}, xs≔{o('L')}, kids≔{x}, m≔{o('M')}⟧"],
                "M": [f"r5[{at}] = {x}", f"r3[{at}].m = {x}", f"top.r = NamedRec ⟦n≔k, s≔{text()}, xs≔{o('L')}, kids≔{o('LL')}, m≔{x}⟧"],
                "R": [f"r3[{at}] = {x}", f"top.r = {x}", f"r3[{at}] = {x}"]}[t])

        fills = 0

        def loop(depth=0):
            nonlocal fills
            rounds = pick([2, 5, 12, 30])
            body, named, left, before = [], [], [], []
            for _ in range(pick([1, 2, 3]) if "twice" in on else 1):
                t, b = pick(["L", "L", "LL", "R", "R", "M"]), self.name("b")
                made = new(t)
                if t == "L" and not depth and has("pop", 0.6):
                    made, fills = "pop(q)", fills+1
                    same = pick([["push(q, hold_big(j*7, 3))"], ["let w = hold_big(j*7, 3)", "push(q, w)", "push(q, w)"], ["push(q, r1[j%3])"], ["push(q, hold_big(j*5, 2))", "push(rows, q[len(q)-1])"]])
                    before.append((f"for j in 0..{rounds+1} {{", f"for j in range({rounds+1}):", same))
                body.append(f"let {b} = {made}")
                named.append((t, b))
                left.append((t, b))
                body += [change(*pick(named), named) for _ in range(ri(0, 3))]
                if has("next", 0.4):
                    m = ri(2, 4)
                    body.append((f"if k%{m} == 1 {{", f"if k%{m} == 1:", ["continue"]))
                if has("names", 0.6):  # a name of an older value, read after the stores
                    u, p = pick(["L", "L", "R"]), self.name("p")
                    body.append(f"let {p} = {old(u)}")
                    named.append((u, p))
                if has("was", 0.5):
                    body.append(pick([f"was = {old('L')}", "s += len(was)+len(was[0])"]))
                while left and chance(0.6):
                    body.append(store(*left.pop(ri(0, len(left)-1))))
            while left:
                body.append(store(*left.pop(ri(0, len(left)-1))))
            body += [change(*pick(named), named) for _ in range(ri(0, 2))]
            if has("more", 0.6):
                body.insert(ri(0, len(body)), store(pick(["L"]), new("L")))
            if has("other", 0.4):  # a use that is not in the list of plain ones
                t, b = pick(named)
                d = self.name("d")
                if t == "L":
                    body.append(pick([f"insert({b}, 0, {text()})", f"s += named_look({b})", (f"for x in {b} {{", f"for x in {b}:", ["s += len(x)"]), f"r1[(k+1)%3] = {b}", (f"if k%2 == 0 {{", "if k%2 == 0:", [f"r4[1] = {b}"])]))
                else:
                    body += [f"let {d} = {b}", change(t, d, named)]
            if depth < 1 and has("inner", 0.7):
                h, p, b2, _ = loop(1)
                before += b2[0]
                at = len(body) if chance(0.7) else 0
                body[at:at] = [(h.replace("k in", "i in"), p.replace("for k", "for i"), b2[1]), "#py i = i0"]  # Python has no scope there
            body += [f"let junk = hold_big(k, {ri(5, 40)})", "s += len(junk)"]
            return f"for k in 0..{rounds} {{", f"for k in range({rounds}):", (before, body), None

        rows = ["let r1 = [hold_big(1, 2), hold_big(2, 2), hold_big(3, 2)]", "let r2 = [named_two(4), named_two(5), named_two(6)]", "let r3 = [named_rec(7), named_rec(8), named_rec(9)]", "let r4 = {0: hold_big(10, 2), 1: hold_big(11, 2), 2: hold_big(12, 2)}",
                "let r5 = [named_map(13), named_map(14), named_map(15)]", "let top = NamedTop ⟦a≔hold_big(16, 2), l≔named_two(17), r≔named_rec(18)⟧", "let rows = [hold_big(19, 2)]", 'let words = ["", ""]' if "words" in on else "let words = [hold_text(1), hold_text(2)]"]
        rest = ["var s = 0", "let k = 0", 'var last = hold_text(0)', "let q: [[str]] = []"]
        if "was" in on:
            rest.append("var was = r1[1]")
        if "first" in on:
            rest.append(f"let first = {old('L')}")
            first = ["push(rows, first)"]
        else:
            first = []
        # one outer variable i for the whole function: a loop inside sees its own
        main = []
        for _ in range(pick([1, 2, 2, 3])):
            h, p, (before, body), _ = loop()
            main += before+[(h, p, body)]
        main += first+(["push(rows, was)"] if "was" in on else [])+["push(words, last)"]
        end = ["var t: long = long(s)", ("for j in 0..3 {", "for j in range(3):", ["t += hold_sum(r1[j])*long(j+1)", "t += hold_sums(r2[j])*long(j+3)", "t += named_sum(r3[j])*long(j+2)", "t += hold_sum(r4[j])*long(j+4)", "t += hold_sum(r5[j][0])+hold_sum(r5[j][1])*long(2)"]),
               "t += hold_sum(top.a)+hold_sums(top.l)*long(5)+named_sum(top.r)", "t += hold_sums(rows)", "t += long(len(words)+len(words[0])+len(words[1])+len(words[len(words)-1]))"]

        def write(lines, py, ind):
            out = []
            for l in lines:
                if isinstance(l, tuple):
                    out += ["\t"*ind+l[1 if py else 0]]+write(l[2], py, ind+1)+([] if py else ["\t"*ind+"}"])
                    continue
                if l.startswith("#py "):
                    if py:
                        out.append("\t"*ind+l[4:])
                    continue
                if py:
                    l = re.sub(r"^(let|var) (\w+)(: [^=]*)? =", r"\2 =", l).replace("⟦", "(").replace("⟧", ")").replace("≔", "=")
                else:
                    l = l.replace("⟦", "{ ").replace("⟧", " }").replace("≔", ": ")
                out.append("\t"*ind+l)
            return out
        h = self.name("named")
        kinds = [("r1", "[[str]]"), ("r2", "[[[str]]]"), ("r3", "[NamedRec]"), ("r4", "{int: [str]}"), ("r5", "[{int: [str]}]"), ("top", "NamedTop"), ("rows", "[[str]]"), ("words", "[str]")]
        world = named_world()
        exec("def it(i):\n\ti0 = i\n"+"\n".join(write(rows+rest+main+end, True, 1))+"\n\treturn t", world)
        want = world["it"]
        part = chance(0.2)  # the loops in a function that gets the older data
        if part:
            self.extra += [f"fn {h}_in(i: int, {', '.join(a+': '+b for a, b in kinds)}) -> int {{"]+write(rest+main+["return s"], False, 1)+["}"]
            inner = write(rows+[f"let s = {h}_in(i, {', '.join(a for a, _ in kinds)})"]+end, False, 1)
        else:
            inner = write(rows+rest+main+end, False, 1)
        calls = 2
        right = [want(i) for i in range(calls)]
        self.extra += [f"fn {h}(i: int) -> int {{"]+inner+[f"\tlet right = [{', '.join(f'((long({w >> 30})<<30) | long({w & ((1 << 30)-1)}))' for w in right)}]", "\treturn match t == right[i] { true => 0, false => 1 }", "}"]
        self.host(h, calls, 0)

    def fill_stmt(self):
        """A round makes a container with a name, fills it in ways that are no plain store of the loop (slots of `parallel
        for`, values of `parallel { }`, insert, push, a called function, an inner loop), and stores it into older data. Python
        follows every round and knows what must stand where at the end, so other texts in reused memory count as wrong."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        if "struct FillRec {" not in self.extra:
            self.extra += ["struct FillRec {", "\tn: int", "\tname: str", "\ttags: [str]", "}",
                           'fn fill_text(i: int) -> str { return "text number "+str(i)+" that is long enough" }',
                           "fn fill_str(i: int) -> str { return fill_text(i) }",
                           "fn fill_rec(i: int) -> FillRec { return FillRec { n: i, name: fill_text(i), tags: [fill_text(i+1)] } }",
                           "fn fill_list(i: int) -> [str] { return [fill_text(i), fill_text(i+1)] }",
                           "fn fill_id_str(s: str) -> int {", "\tif s == \"\" { return 0 }", "\tlet p = split(s, \" \")", "\tif len(p) != 7 { return -1000000 }", "\tlet i = int(p[2])",
                           "\treturn match s == fill_text(i) { true => i, false => -1000000 }", "}",
                           "fn fill_id_rec(x: FillRec) -> int { return match x.name == fill_text(x.n) && len(x.tags) == 1 && x.tags[0] == fill_text(x.n+1) { true => x.n, false => -1000000 } }",
                           "fn fill_id_list(x: [str]) -> int {", "\tif len(x) == 0 { return 0 }", "\tlet i = fill_id_str(x[0])", "\treturn match len(x) == 2 && fill_id_str(x[1]) == i+1 { true => i, false => -1000000 }", "}"]
        k = pick(["str", "str", "rec", "list"])
        ty = {"str": "str", "rec": "FillRec", "list": "[str]"}[k]
        if f"struct FillBox_{k} {{" not in self.extra:
            self.extra += [f"struct FillBox_{k} {{", f"\tv: [{ty}]", f"\trows: [[{ty}]]", "}",
                           f"fn fill_new_{k}(n: int, e: int) -> [{ty}] {{ return map(range(0, n), i => fill_{k}(i+e)) }}",
                           f"fn fill_put_{k}(b: [{ty}], j: int, e: int) {{ b[j] = fill_{k}(e) }}", f"fn fill_push_{k}(b: [{ty}], e: int) {{ push(b, fill_{k}(e)) }}",
                           f"fn fill_ins_{k}(b: [{ty}], e: int) {{ insert(b, 0, fill_{k}(e)) }}",
                           f"fn fill_all_{k}(b: [{ty}], e: int) {{", f"\tfor j in 0..len(b) {{ b[j] = fill_{k}(j+e) }}", "}",
                           f"fn fill_sum_{k}(b: [{ty}]) -> long {{", "\tvar t: long = 0", f"\tfor j in 0..len(b) {{ t += long(fill_id_{k}(b[j]))*(j%97+1) }}", "\treturn t", "}"]
        empty = {"str": '""', "rec": "fill_rec(0)", "list": "[]"}[k]
        h = self.name("fill")
        outer, rounds, slots = pick([1, 1, 1, 2, 3]), pick([2, 5, 12, 20]), ri(1, 5)
        total = outer*rounds
        # an id in a round: the text, and its value for r
        def ident():
            a, c = pick([1, 10, 100]), ri(1, 900)
            return f"r*{a}+{c}", lambda r: r*a+c
        n = pick([1, 2, 3, 8, 40, 300])
        e, ev = ident()
        item = lambda t: f"fill_{k}({t})"
        # each step: lines, and what it does to the list in Python
        how = pick(["array", "array", "array", "literal", "call", "map"])
        if how == "array":
            fill = "g_repeat" if k == "rec" else "array"
            start, model = f"{fill}({n}, {empty})", lambda r: [0]*n
        elif how == "literal":
            m = ri(1, 3)
            start, model = "["+", ".join(item(f"{e}+{i}") for i in range(m))+"]", lambda r: [ev(r)+i for i in range(m)]
        elif how == "call":
            start, model = f"fill_new_{k}({n}, {e})", lambda r: [ev(r)+i for i in range(n)]
        else:
            start, model = f"map(range(0, {n}), i => {item('i+'+e)})", lambda r: [ev(r)+i for i in range(n)]

        new = [True]  # `parallel for` writes only into an array that nothing touched before

        def step(x, deep=True):
            e, ev = ident()
            c = pick(["par", "par", "lines", "insert", "insert", "push", "fn", "fnpush", "fnins", "fnall", "nest", "nest", "pop"])
            if c == "par" and not (new[0] and deep):
                c = "insert"
            new[0] = False
            at = ri(0, 7)
            def put(l, i, v): l[i%len(l)] = v
            if c == "par":
                if chance(0.3):
                    q = ri(2, 4)
                    return [f"parallel for j in 0..len({x}) {{", f"\tif j%{q} == 0 {{ {x}[j] = {item('j+'+e)} }}", "}"], lambda l, r: l.__setitem__(slice(None), [ev(r)+i if i%q == 0 else v for i, v in enumerate(l)])
                return [f"parallel for j in 0..len({x}) {{ {x}[j] = {item('j+'+e)} }}"], lambda l, r: l.__setitem__(slice(None), [ev(r)+i for i in range(len(l))])
            if c == "lines":
                p = self.name("p")
                return ["parallel {", f"\tlet {p}a = {item(e)}", f"\tlet {p}b = {item(e+'+1')}", "}", f"{x}[{at}%len({x})] = {p}a", f"push({x}, {p}b)"], lambda l, r: (put(l, at, ev(r)), l.append(ev(r)+1))
            if c == "insert":
                return [f"insert({x}, {at}%len({x}), {item(e)})"], lambda l, r: l.insert(at%len(l), ev(r))
            if c == "push":
                return [f"push({x}, {item(e)})"], lambda l, r: l.append(ev(r))
            if c == "fn":
                return [f"fill_put_{k}({x}, {at}%len({x}), {e})"], lambda l, r: put(l, at, ev(r))
            if c == "fnpush":
                return [f"fill_push_{k}({x}, {e})"], lambda l, r: l.append(ev(r))
            if c == "fnins":
                return [f"fill_ins_{k}({x}, {e})"], lambda l, r: l.insert(0, ev(r))
            if c == "fnall":
                return [f"fill_all_{k}({x}, {e})"], lambda l, r: l.__setitem__(slice(None), [ev(r)+i for i in range(len(l))])
            if c == "pop":
                return [f"if len({x}) > 1 {{ pop({x}) }}"], lambda l, r: l.pop() if len(l) > 1 else None
            if not deep:
                return step(x, False)
            times = ri(1, 5)
            if chance(0.5):  # an inner loop whose values depend on its own variable
                v = self.name("q")
                w = pick(["insert", "push", "slot"])
                line = {"insert": f"insert({x}, 0, {item(e+'+'+v)})", "push": f"push({x}, {item(e+'+'+v)})", "slot": f"{x}[{v}%len({x})] = {item(e+'+'+v)}"}[w]
                def do(l, r):
                    for q in range(times):
                        l.insert(0, ev(r)+q) if w == "insert" else l.append(ev(r)+q) if w == "push" else put(l, q, ev(r)+q)
                return [f"for {v} in 0..{times} {{"]+([f"\tlet waste = map(range(0, 9), i => fill_text(i+{v}))"] if chance(0.5) else [])+["\t"+line, "}"], do
            lines, f = step(x, False)
            return [f"for _ in 0..{times} {{"]+["\t"+l for l in lines]+["}"], lambda l, r: [f(l, r) for _ in range(times)]

        x = "b"
        body, steps = [f"let b: [{ty}] = {start}"], []
        for _ in range(ri(1, 3)):
            lines, f = step(x)
            if chance(0.2) and not lines[0].startswith("parallel for"):
                q = ri(2, 3)
                lines, f = [f"if r%{q} == 0 {{"]+["\t"+l for l in lines]+["}"], (lambda f, q: lambda l, r: f(l, r) if r%q == 0 else None)(f, q)
            body += lines
            steps.append(f)
        junk = "let junk = map(range(0, 20), i => fill_text(i*7+r))"
        if chance(0.5):
            body.insert(ri(0, 1), junk)
        place = pick(["rows", "rows", "box", "field", "map"])
        before = {"rows": [f"let a: [[{ty}]] = array({slots}, [])"], "box": [f"let w = FillBox_{k} {{ v: [], rows: array({slots}, []) }}"],
                  "field": [f"let w = FillBox_{k} {{ v: [], rows: [] }}"], "map": [f"let a: {{int: [{ty}]}} = {{}}", f"for i in 0..{slots} {{ a[i] = [] }}"]}[place]
        target = {"rows": f"a[r%{slots}]", "box": f"w.rows[r%{slots}]", "field": "w.v", "map": f"a[r%{slots}]"}[place]
        if place == "field":
            slots = 1
        cond = pick([0, 0, 0, 2, 3])
        body.append(f"if r%{cond} == 1 {{ {target} = b }}" if cond else f"{target} = b")
        new[0] = False
        late = step(x) if chance(0.25) else None  # the round goes on with it after the store
        if late:
            body += late[0]
        if junk not in body or chance(0.3):
            body.append(junk.replace("junk", "more"))
        model_rows = [[] for _ in range(slots)]
        for r in range(total):
            l = model(r)
            for f in steps:
                f(l, r)
            if not cond or r%cond == 1:
                model_rows[r%slots] = l
            if late:
                late[1](l, r)
        want = sum((s+1)*sum(v*(j%97+1) for j, v in enumerate(l)) for s, l in enumerate(model_rows))
        loop = [f"for o in 0..{outer} {{", f"\tfor i in 0..{rounds} {{", f"\t\tlet r = o*{rounds}+i"]+["\t\t"+l for l in body]+["\t}", "}"] if outer > 1 else [f"for r in 0..{rounds} {{"]+["\t"+l for l in body]+["}"]
        read = {"rows": "a[s]", "box": "w.rows[s]", "field": "w.v", "map": "a[s]"}[place]
        big = " | ".join(f"(long({want >> (30*i) & ((1 << 30)-1)})<<{30*i})" for i in range(3) if want >> (30*i)) or "long(0)"
        self.extra += [f"fn {h}(k: int) -> int {{"]+["\t"+l for l in before+loop]+["\tlet waste = map(range(0, 300), i => fill_text(i+k))", "\tvar t: long = 0", f"\tfor s in 0..{slots} {{ t += fill_sum_{k}({read})*(s+1) }}",
                       f"\treturn match t == ({big}) && len(waste) == 300 {{ true => 0, false => 1 }}", "}"]
        self.host(h, ri(1, 3), 0)

    def frame_stmt(self):
        """Functions with loops that replace fields, items, map values and texts in the data of their parameters and of
        the module, called once, in loops that free, and through functions in between; texts and lists that the data shares
        with names of the function itself; `return` and `fail` in the middle of a loop. Python runs the same steps."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        if "struct FrameW {" not in self.extra:
            self.extra += ["struct FrameW {", "\ta: str", "\tb: str", "\tl: [int]", "\tt: [str]", "\tg: [[int]]", "\tm: {int: str}", "\tw: [FrameS]", "}",
                           "struct FrameS {", "\ts: str", "\tv: [str]", "}",
                           'fn frame_text(i: int) -> str { return "text number "+str(i)+" that is long enough" }',
                           'fn frame_new() -> FrameW { return FrameW { a: frame_text(0), b: "", l: [0], t: [frame_text(1), frame_text(2)], g: [[1], [2], [3]], m: {0: frame_text(3), 1: frame_text(4)}, w: [FrameS { s: frame_text(5), v: [frame_text(6)] }, FrameS { s: "", v: [""] }] } }',
                           "fn frame_id(s: str) -> long {", '\tif s == "" { return 0 }', '\tlet p = split(s, "text number ")', "\tvar t: long = 0", "\tfor i in 1..len(p) {", '\t\tlet n = int(split(p[i], " ")[0])',
                           "\t\tt = (t*31+long(n))%long(1000003)", "\t}", "\tif s != join(map(p[1..], x => \"text number \"+x), \"\") || p[0] != \"\" || !ends_with(s, \"enough\") { return 777777 }", "\treturn t", "}",
                           "fn frame_ids(v: [str]) -> long {", "\tvar t: long = long(len(v))", "\tfor s in v { t = (t*131+frame_id(s))%long(1000003) }", "\treturn t", "}",
                           "fn frame_ints(v: [int]) -> long {", "\tvar t: long = long(len(v))", "\tfor s in v { t = (t*131+long(s))%long(1000003) }", "\treturn t", "}",
                           "fn frame_sum(w: FrameW) -> long {", "\tvar t = frame_ids([w.a, w.b, w.m[0], w.m[1], w.w[0].s, w.w[1].s])", "\tt = (t*7+frame_ints(w.l)+frame_ids(w.t)*3)%long(1000003)",
                           "\tfor x in w.g { t = (t*7+frame_ints(x))%long(1000003) }", "\tfor x in w.w { t = (t*7+frame_ids(x.v))%long(1000003) }", "\treturn t", "}",
                           'var frame_a = ""', "var frame_t: [str] = []"]
        P = 1000003

        def ids(s):
            t = 0
            for n in s:
                t = (t*31+n) % P
            return t

        def many(v, f):
            t = len(v)
            for s in v:
                t = (t*131+f(s)) % P
            return t

        class W:  # a text is the tuple of its numbers
            def __init__(s):
                s.a, s.b, s.l, s.t, s.g, s.m = (0,), (), [0], [(1,), (2,)], [[1], [2], [3]], [(3,), (4,)]
                s.w = [[(5,), [(6,)]], [(), [()]]]

            def sum(s):
                t = many([s.a, s.b, *s.m, s.w[0][0], s.w[1][0]], ids)
                t = (t*7+many(s.l, int)+many(s.t, ids)*3) % P
                for x in s.g:
                    t = (t*7+many(x, int)) % P
                for x in s.w:
                    t = (t*7+many(x[1], ids)) % P
                return t

        class Stop(Exception):
            pass

        G = {"a": (), "t": []}
        fns = []  # (name, python function(w, n), gives text)
        h = self.name("frame")

        def tab(v):
            return ["\t"+l for l in v]

        def text(env, i):
            """A text from what there is: new ones and shared ones."""
            c = pick(["new", "new", "new", "new", "a", "b", "t", "m", "s", "seen", "global", "item", "both"])
            d = ri(0, 900)
            return {"new": (f"frame_text({i}+{d})", lambda w, e, i: (i+d,)), "a": ("w.a", lambda w, e, i: w.a), "b": ("w.b", lambda w, e, i: w.b), "t": ("w.t[0]", lambda w, e, i: w.t[0]),
                    "m": ("w.m[1]", lambda w, e, i: w.m[1]), "s": ("w.w[0].s", lambda w, e, i: w.w[0][0]), "seen": ("seen", lambda w, e, i: e["seen"]), "global": ("frame_a", lambda w, e, i: G["a"]),
                    "item": ("w.w[1].v[0]", lambda w, e, i: w.w[1][1][0]), "both": (f"frame_text({i})+frame_text({i}+{d})", lambda w, e, i: (i, i+d))}[c]

        def set_(o, k, v):
            if isinstance(o, (list, dict)):
                o[k] = v
            else:
                setattr(o, k, v)

        def step(i, depth, stops):
            """(lines, f(w, e, i)) for one step of a round; i: the number of the round in the program."""
            t, tf = text(None, i)
            u, uf = text(None, i)
            k = ri(0, 1)
            c = pick(["a", "a", "b", "l", "l", "t", "titem", "g", "g", "m", "m", "ws", "wv", "wvitem", "w", "seen", "all", "mine", "mine2", "ga", "gt", "gitem", "if", "for", "call", "call", "let", "stop", "tl", "swap"])
            if c in ("a", "b"):
                return [f"w.{c} = {t}"], lambda w, e, i: setattr(w, c, tf(w, e, i))
            if c == "l":
                n = pick([1, 3, 40])
                return [f"w.l = map(range(0, {n}), j => j+{i})"], lambda w, e, i: setattr(w, "l", [j+i for j in range(n)])
            if c == "t":
                return [f"w.t = [{t}, {u}]"], lambda w, e, i: setattr(w, "t", [tf(w, e, i), uf(w, e, i)])
            if c == "titem":
                return [f"w.t[{k}] = {t}"], lambda w, e, i: set_(w.t, k, tf(w, e, i))
            if c == "g":
                return [f"w.g[{i}%3] = [{i}, {k}, 7]"], lambda w, e, i: set_(w.g, i % 3, [i, k, 7])
            if c == "m":
                return [f"w.m[{k}] = {t}"], lambda w, e, i: set_(w.m, k, tf(w, e, i))
            if c == "ws":
                return [f"w.w[{k}].s = {t}"], lambda w, e, i: set_(w.w[k], 0, tf(w, e, i))
            if c == "wv":
                return [f"w.w[{k}].v = [{t}]"], lambda w, e, i: set_(w.w[k], 1, [tf(w, e, i)])
            if c == "wvitem":
                return [f"w.w[{k}].v[0] = {t}"], lambda w, e, i: set_(w.w[k][1], 0, tf(w, e, i))
            if c == "w":
                return [f"w.w[{k}] = FrameS {{ s: {t}, v: [{u}] }}"], lambda w, e, i: set_(w.w, k, [tf(w, e, i), [uf(w, e, i)]])
            if c == "seen":
                return [f"seen = {t}"], lambda w, e, i: set_(e, "seen", tf(w, e, i))
            if c == "all":
                return [f"if len(all) < 40 {{ push(all, {t}) }}"], lambda w, e, i: e["all"].append(tf(w, e, i)) if len(e["all"]) < 40 else None
            if c == "mine":  # data of the function itself that shows a text of the parameter's, and back
                return [f"mine.a = {t}", "w.b = mine.a"], lambda w, e, i: (setattr(e["mine"], "a", tf(w, e, i)), setattr(w, "b", e["mine"].a))
            if c == "mine2":
                return [f"mine.t = w.t", f"w.t = [mine.t[0], {t}]"], lambda w, e, i: (setattr(e["mine"], "t", w.t), setattr(w, "t", [e["mine"].t[0], tf(w, e, i)]))
            if c == "ga":
                return [f"frame_a = {t}"], lambda w, e, i: set_(G, "a", tf(w, e, i))
            if c == "gt":
                return [f"frame_t = [{t}, {u}]"], lambda w, e, i: set_(G, "t", [tf(w, e, i), uf(w, e, i)])
            if c == "gitem":
                return [f"if len(frame_t) > 0 {{ frame_t[0] = {t} }}"], lambda w, e, i: set_(G["t"], 0, tf(w, e, i)) if G["t"] else None
            if c == "tl":
                q = self.name("z")
                return [f"let {q} = w.l", f"w.l = [len({q}), {i}]"], lambda w, e, i: setattr(w, "l", [len(w.l), i])
            if c == "swap":
                q = self.name("z")
                return [f"let {q} = w.a", "w.a = w.b", f"w.b = {q}"], lambda w, e, i: (lambda a, b: (setattr(w, "a", b), setattr(w, "b", a)))(w.a, w.b)
            if c == "let":
                q = self.name("z")
                a, af = step(i, depth, stops) if depth else ([], lambda w, e, i: None)

                def do(w, e, i):
                    v = tf(w, e, i)
                    af(w, e, i)
                    w.a = v
                return [f"let {q} = {t}"]+a+[f"w.a = {q}"], do
            if c == "stop" and stops:
                at, what = ri(1, 25), stops
                q = self.name("z")
                return [f"let {q} = {t}", f"if {i} == {at} {{ {'return' if what == 'return' else 'fail('} {q}{'' if what == 'return' else ')'} }}"], lambda w, e, i: stop(tf(w, e, i)) if i == at else None
            if depth and c == "if":
                m = ri(2, 4)
                a, af = block(i, depth-1, stops)
                return [f"if {i}%{m} == 0 {{"]+tab(a)+["}"], lambda w, e, i: af(w, e, i) if i % m == 0 else None
            if depth and c == "for":
                q, n = self.name("i"), ri(1, 4)
                a, af = block(q, depth-1, stops)

                def run(w, e, i):
                    for j in range(n):
                        af(w, e, j)
                return [f"for {q} in 0..{n} {{"]+tab(a)+["}"], run
            if c == "call" and fns:
                f, ff = pick(fns)
                n = ri(1, 3)
                return [f"seen = {f}(w, {n})"], lambda w, e, i: set_(e, "seen", ff(w, n))
            return [f"w.a = {t}"], lambda w, e, i: setattr(w, "a", tf(w, e, i))

        def stop(v):
            raise Stop(v)

        def block(i, depth, stops):
            s = [step(i, depth, stops) for _ in range(ri(1, 3))]

            def run(w, e, i):
                for _, f in s:
                    f(w, e, i)
            return [l for a, _ in s for l in a], run

        for k in range(ri(1, 3)):
            name, fails, i = f"{h}f{k}", chance(0.25), self.name("i")
            pre = block("n", 0, "") if chance(0.4) else ([], lambda w, e, i: None)
            body, bf = block(i, 2, "fail" if fails else "return")
            extra = pick([1, 5, 30])
            give, gf = pick([("seen", lambda w, e: e["seen"]), ("w.a", lambda w, e: w.a), ("mine.a", lambda w, e: e["mine"].a), ('join(all, "")', lambda w, e: tuple(n for s in e["all"] for n in s))])
            real = name+"x" if fails else name
            src = [f"fn {real}(w: FrameW, n: int) -> str{'!' if fails else ''} {{"]+tab(['var seen = ""', "let all: [str] = []", "let mine = frame_new()"]+pre[0]+[f"for {i} in 0..n+{extra} {{"]+tab(body)+["}", f"return {give}"])+["}"]
            if fails:
                src += [f"fn {name}(w: FrameW, n: int) -> str {{", f"\treturn match {real}(w, n) {{", "\t\tok(x) => x", "\t\terr(x) => x", "\t}", "}"]
            self.extra += src

            def run(w, n, pre=pre, bf=bf, extra=extra, gf=gf):
                e = {"seen": (), "all": [], "mine": W()}
                try:
                    pre[1](w, e, n)
                    for i in range(n+extra):
                        bf(w, e, i)
                except Stop as s:
                    return s.args[0]
                return gf(w, e)
            fns.append((name, run))
        # the calls: once, then in a loop that frees, with names that show the data from before
        f, ff = fns[-1]
        g, gf = pick(fns)
        rounds, n = pick([1, 4, 12]), ri(1, 20)
        lines = ["let w = frame_new()", 'frame_a = ""', "frame_t = []", "var t: long = 0", f"t += frame_id({f}(w, {n}))", "let before = w.a", "let list = w.t"]
        w = W()
        t = ids(ff(w, n))
        before, lst = w.a, w.t
        lines += [f"for l in 0..{rounds} {{", "\tlet a = w.a", "\tlet row = w.l", f"\tlet s = {g}(w, l%7)", "\tlet waste = map(range(0, 30), j => frame_text(j+l))", "\tt = (t*31+frame_id(s)+frame_id(a)+frame_ints(row)+long(len(waste)))%long(1000003)", "}"]
        for l in range(rounds):
            a, row = w.a, w.l
            s = gf(w, l % 7)
            t = (t*31+ids(s)+ids(a)+many(row, int)+30) % P
        lines += ["let waste = map(range(0, 300), j => frame_text(j))", "t = t*7+frame_sum(w)+frame_id(before)+frame_ids(list)+frame_id(frame_a)+frame_ids(frame_t)+long(len(waste))"]
        t = t*7+w.sum()+ids(before)+many(lst, ids)+ids(G["a"])+many(G["t"], ids)+300
        q = self.name("ok")
        self.emit(f"let {q} = {h}()")
        self.extra += [f"fn {h}() -> str {{"]+tab(lines+[f'return match t == long({t}) {{ true => "", false => "SELFCHECK failed: "+str(t)+" for {t}" }}'])+["}"]
        self.emit(f'if {q} != "" {{ print({q}) }}')

    def called_stmt(self):
        """Functions that replace values in the data of their caller, called from loops: directly, through other functions,
        by themselves again, from a loop inside of the loop, in the condition of a `while` and from the callback of `map`;
        with everything that can still hold the old value. Python runs the same functions, so the end is known."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        self.hold_helpers()
        if "struct CallG {" not in self.extra:
            self.extra += ["struct CallR {", "\tn: int", "\ts: str", "\txs: [str]", "\tkids: [[str]]", "}",
                           "struct CallG {", "\ts: int", "\titems: [str]", "\tother: [str]", "\trows: [[str]]", "\trec: CallR", "\tfocus: CallR", "\trecs: [CallR]", "\tm: {int: [str]}", "\tq: [[str]]", "\topt: [str]?", "\tname: str", "}",
                           "fn call_r(i: int) -> CallR { return CallR { n: i, s: hold_text(i), xs: [hold_text(i), hold_text(i+1)], kids: [[hold_text(i+2), hold_text(i+3)], [hold_text(i+4), hold_text(i+5)]] } }",
                           "fn call_g(i: int) -> CallG {", "\treturn CallG { s: i, items: hold_big(i, 3), other: hold_big(i+1, 2), rows: [hold_big(i, 2), hold_big(i+3, 2), hold_big(i+5, 2)], rec: call_r(i), focus: call_r(i+7), recs: [call_r(1), call_r(2), call_r(3)], m: {0: hold_big(1, 2), 1: hold_big(2, 2)}, q: [], opt: none, name: hold_text(i) }", "}",
                           "fn call_len(v: [str]) -> int { return len(v)+len(v[0]) }", "interface CallAct {", "\tfn call_act(x: Self, g: CallG, f: int)", "}", "struct CallA {", "\tn: int", "}", "struct CallB {", "\tn: int", "}",
                           "impl CallAct for CallA {", "\tfn call_act(x: CallA, g: CallG, f: int) { g.items = hold_big(f+x.n, 3) }", "}",
                           "impl CallAct for CallB {", "\tfn call_act(x: CallB, g: CallG, f: int) {", "\t\tg.rec = call_r(f+x.n)", "\t\tg.other = g.rec.xs", "\t}", "}",
                           "fn call_put(g: CallG, v: [str]) { g.items = v }", "fn call_same(v: [str]) -> [str] { return v }", "fn call_add(g: CallG, n: int) { g.s = (g.s*31+n)%1000003 }",
                           "fn call_rsum(r: CallR) -> long { return long(r.n)+hold_sum([r.s])*3+hold_sum(r.xs)*5+hold_sums(r.kids)*7 }",
                           "fn call_sum(g: CallG) -> long {", "\tvar t = long(g.s)+hold_sum(g.items)*3+hold_sum(g.other)*5+hold_sums(g.rows)*7+call_rsum(g.rec)*11+call_rsum(g.focus)*13+hold_sum(g.m[0])*17+hold_sum(g.m[1])*19+hold_sums(g.q)*23+hold_sum([g.name])*29",
                           "\tfor r in g.recs { t = t*3+call_rsum(r) }", "\tif let o = g.opt { t += hold_sum(o)*31 }", "\treturn t%long(1000000007)", "}"]
        ways = ["alias", "local", "twice", "param", "same", "back", "pop", "give", "while", "callback", "option", "items", "slice", "early", "loop", "again", "inner", "last", "never", "two", "literal", "name", "condition", "filled", "filled", "cross", "cross", "task", "value", "impl", "fail", "fail"]
        on = {pick(ways) for _ in range(pick([1, 2, 4, 6]))}
        if os.environ.get("CALLED_WAYS") is not None:
            on = set(os.environ["CALLED_WAYS"].split(","))
        fns = []  # (name, with a number of rounds, lines): those written first are called by later ones

        def num():
            return f"f+{ri(1, 99)}"

        def text():
            return f"hold_text({num()})"

        def made():
            return pick([f"[{text()}, {text()}]", f"[{text()}, {text()}, {text()}]", f"hold_big({num()}, {pick([2, 3, 30])})"])

        def rec():
            return pick([f"call_r({num()})", f"CallR ⟦n≔{num()}, s≔{text()}, xs≔[{text()}, {text()}], kids≔[[{text()}, {text()}], {made()}]⟧"])

        def lists():
            return pick(["g.items", "g.items", "g.other", f"g.rows[(f+{ri(0, 2)})%3]", "g.rec.xs", f"g.recs[(f+{ri(0, 2)})%3].xs", "g.rec.kids[1]", f"g.m[f%2]", "g.focus.xs"])

        def replace():
            """new data in the place of old data"""
            j = self.name("j")
            return pick([lambda: [f"{lists()} = {made()}"], lambda: [f"{lists()} = {made()}"], lambda: [f"g.rec = {rec()}"], lambda: [f"g.recs[(f+{ri(0, 2)})%3] = {rec()}"], lambda: [f"g.rec.kids = [{made()}, {made()}]"],
                         lambda: ["g.items = []", (f"for {j} in 0..{ri(2, 9)} {{", f"for {j} in range({9}):", [f"push(g.items, hold_text(f+{j}))"])], lambda: [f"g.name = {text()}"], lambda: [f"g.rec.s = {text()}", f"{lists()}[1] = {text()}"],
                         lambda: [f"g.rows = [{made()}, {made()}, {made()}]"], lambda: [f"g.m = {{0: {made()}, 1: {made()}}}"], lambda: [(f"if len({'g.other'}) < 40 {{", "if len(g.other) < 40:", [f"push(g.other, {text()})"])]])()

        def fixed(l):  # the same number of rounds in both languages
            if isinstance(l, tuple) and "range(9)" in l[1]:
                return l[0], l[1].replace("range(9)", f"range({re.search(r'[.][.]([0-9]+)', l[0])[1]})"), l[2]
            return l

        def more():
            return [fixed(l) for l in replace()]

        def call(g="g"):
            if not fns:
                return ["call_add(g, f)"]
            name, again, _ = pick(fns)
            return [f"{name}({g}, {pick(['f', 'f+1', 'f*2'])}{', '+str(ri(0, 3)) if again else ''})"]

        def look(v):
            return f"call_add(g, len({v})+len({v}[0])+len({v}[1]))"

        def change():
            return more() if chance(0.5) else call()

        def hold():
            """one way to still have an old value"""
            v, u = self.name("v"), self.name("u")
            w = pick(sorted(on-{"never", "again", "two", "last", "inner", "cross", "task", "value", "impl", "fail"}) or ["plain"])
            if w == "alias":
                return [pick([f"g.focus = g.recs[{ri(0, 2)}]", "g.other = g.items", "g.rows[1] = g.items", "g.rec.xs = g.items", f"g.recs[{ri(0, 2)}] = g.focus", "push(g.rows, g.items)\nremove(g.rows, 0)"])]+(change() if chance(0.5) else [])
            if w == "local":
                return [f"let {v} = {lists()}"]+change()+change()+[look(v)]
            if w == "name":
                return [f"let {v} = {pick(['g.name', 'g.rec.s', 'g.items[1]'])}"]+change()+change()+[f"call_add(g, len({v}))"]
            if w == "twice":
                return [f"let {v} = {made()}", f"{lists()} = {v}", f"{lists()} = {v}"]
            if w == "param":
                return pick([["call_put(g, g.items)"], ["call_put(g, g.other)"], [f"let {v} = {made()}", f"call_put(g, {v})", f"g.other = {v}"], [f"call_put(g, {made()})"]])
            if w == "same":
                return [f"g.items = call_same({pick(['g.items', 'g.other', made()])})"]
            if w == "back":
                a = pick(["g.items", "g.other", "g.rec.xs"])
                return [f"let {v} = {a}", f"{a} = {made()}"]+(change() if chance(0.5) else [])+[pick([f"{a} = {v}", f"call_put(g, {v})"])]
            if w == "pop":
                return pick([[f"let {v} = {made()}", f"push(g.q, {v})", f"push(g.q, {v})"], [f"push(g.q, {pick(['g.items', made()])})"], [("if len(g.q) > 0 {", "if len(g.q) > 0:", [f"{lists()} = pop(g.q)"])], [("if len(g.q) > 1 {", "if len(g.q) > 1:", ["g.other = pop(g.q)", "g.items = pop(g.q)"])]])
            if w == "give":
                f = self.name("give")
                self_fns.append((f, ["let was = g.items"]+more()+[f"return {pick(['was', 'g.items', 'g.rec.xs'])}"]))
                return [f"let {v} = {f}(g, f)"]+change()+[look(v)]+([f"g.other = {v}"] if chance(0.4) else [])
            if w in ("while", "condition"):
                f, n = self.name("cond"), self.name("n")
                self_fns.append((f, more()+[f"return g.items"]))
                return [f"var {n} = 0", (f"while len({f}(g, {n})) > 1 && {n} < 3 {{", f"while len({f}(g, {n})) > 1 and {n} < 3:", [f"let {v} = g.items"]+change()+[look(v), f"{n} += 1"])]
            if w == "callback":
                f = self.name("back")
                self_texts.append((f, more()+[f"return x"]))
                return [f"let {v} = map(g.items, x => {f}(g, f, x))", look(v)]+([f"g.other = {v}"] if chance(0.3) else [])
            if w == "option":
                return pick([[f"g.opt = {pick([made(), 'g.items'])}"], [f"#py {v} = g.opt", (f"if let {v} = g.opt {{", f"if {v} is not None:", [f"g.opt = {made()}"]+change()+[look(v)])]])
            if w == "items":
                return [(f"for {v} in {pick(['g.items', 'g.other', 'g.rec.xs'])} {{", None, pick([["g.items = hold_big(f, 2)"], ["g.other = hold_big(f+3, 3)"], ["g.rec = call_r(f)"]])+[f"call_add(g, len({v}))"])]
            if w == "filled":  # one value in n places, though nobody reads it out of data
                return pick([[f"g.rows = g_repeat(3, {made()})"], [f"let {v} = {made()}", f"g.rows = g_repeat(3, {v})"], [f"g.rec.kids = g_repeat(2, {made()})"], [f"g.rows = g_repeat(3, g.items)"]])+[f"g.rows[(f+{ri(0, 2)})%3] = {made()}"]*ri(0, 1)+(change() if chance(0.5) else [])
            if w == "slice":
                return [f"let {v} = {pick(['g.rows', 'g.rec.kids'])}[0..2]"]+change()+[look(f"{v}[1]")]+(["g.rows[0] = "+v+"[0]"] if chance(0.4) else [])
            if w == "early":
                return [(f"if f%{ri(2, 5)} == 1 {{", None, change()+["return"])]
            if w == "loop":
                return [(f"for {u} in 0..{ri(2, 4)} {{", f"for {u} in range(RANGE):", [f"let {v} = {lists()}"]+change()+[look(v)])]
            if w == "literal":
                return [f"let {v} = {made()}", pick([f"g.rec = CallR ⟦n≔f, s≔{text()}, xs≔{v}, kids≔[{v}, {made()}]⟧", f"g.rows = [{v}, {made()}, {v}]", f"g.m = {{0: {v}, 1: {v}}}", f"g.rec.kids = [g.items, {v}]"])]
            return more()

        def lines(n):
            out = []
            for _ in range(n):
                out += pick([more, call, hold, hold, hold])()
            return out

        def heads(v):  # what follows from the head in Fledge
            out = []
            for l in v:
                if isinstance(l, tuple):
                    h, p, b = l
                    if p is None:
                        p = re.sub(r" \{$", ":", h)
                    if "RANGE" in p:
                        p = p.replace("RANGE", re.search(r"[.][.]([0-9]+)", h)[1])
                    out.append((h, p, heads(b)))
                else:
                    out += l.split("\n")
            return out

        src, py, self_fns, self_texts = [], [], [], []

        def define(name, params, result, body):
            body = heads(body)
            src.extend([f"fn {name}({params}){' -> '+result if result else ''} {{"]+named_write(body, False, 1)+["}"])
            py.extend([f"def {name}({', '.join(p.split(':')[0] for p in params.split(', '))}):"]+named_write(body, True, 1)+["\tpass"])

        def helpers():
            while self_fns or self_texts:
                if self_fns:
                    n, b = self_fns.pop()
                    define(n, "g: CallG, f: int", "[str]", b)
                else:
                    n, b = self_texts.pop()
                    define(n, "g: CallG, f: int, x: str", "str", b)
        base = self.name("called")
        for k in range(ri(1, 4)):
            name, again = f"{base}f{k}", "again" in on and chance(0.5)
            body = lines(ri(1, 4))
            if again:
                body = [("if n == 0 {", None, ["return"])]+(body+[f"{name}(g, f+1, n-1)"] if chance(0.5) else [f"{name}(g, f+1, n-1)"]+body)
            helpers()
            define(name, "g: CallG, f: int"+(", n: int" if again else ""), "", body)
            fns.append((name, again, None))
        if "never" in on:
            define(f"{base}never", "g: CallG, f: int", "", ["g.other = g.items", "g.focus = g.rec", "push(g.q, g.other)"])
        rounds = pick([2, 5, 12, 30])
        body = ["let a = g.items", "let r = g.rec"] if chance(0.5) else []
        looks = [look("a"), look("r.xs"), "call_add(g, len(r.s))"] if body else []
        body += call()+(call() if chance(0.4) else [])
        if "last" in on:
            body += [look("last"), f"last = {lists()}"]
        if "inner" in on or "loop" in on:
            z = self.name("z")
            body += [pick([(f"for {z} in 0..3 {{", f"for {z} in range(3):", [f"let w{z} = g.items"]+call()+[look("w"+z)]), (f"for {z} in g.items {{", None, call()+[f"call_add(g, len({z}))"])])]
        hosted = True
        if "cross" in on:  # texts and lists of one piece of older data go into another, with a loop in another function too
            c, z = self.name("cross"), self.name("z")
            some = lambda: [pick(["a.name = b.name", "a.items[1] = b.rec.s", "a.rec.s = b.items[0]", "a.other = b.items", "a.rows[1] = b.rec.xs", "a.recs[0] = b.rec", "a.name = b.recs[1].s"]) for _ in range(ri(1, 2))]
            new = lambda: [pick([f"b.name = {text()}", f"b.items = {made()}", f"b.rec = {rec()}", f"b.recs[1] = {rec()}", f"b.items[0] = {text()}"]) for _ in range(ri(1, 2))]
            inside = some()+new() if chance(0.5) else new()+some()+new()
            define(c, "a: CallG, b: CallG, f: int", "", [(f"for {z} in 0..{ri(2, 6)} {{", f"for {z} in range(RANGE):", inside)] if chance(0.6) else inside)
            body += [f"{c}(g, h, f)"]+([f"{c}(h, g, f+1)"] if chance(0.5) else [])+call()+(call("h") if chance(0.5) else [])
        if "task" in on:
            v = self.name("tk")
            body += [f"#fl let {v} = spawn call_len(g.items)", f"#py {v} = call_len(g.items)"]+change()+[f"#fl call_add(g, wait({v}))", f"#py call_add(g, {v})"]
        plain = [n for n, again, _ in fns if not again]
        if "value" in on and plain:
            hosted, v = False, self.name("fv")
            body += [f"let {v}: fn(CallG, int) = {pick(plain)}", "let wasv = g.items", f"{v}(g, f)", f"{v}(g, f+3)", look("wasv")]
        if "impl" in on:
            hosted, v = False, self.name("acts")
            body += [f"let {v}: [CallAct] = [CallA ⟦n≔1⟧, CallB ⟦n≔2⟧]", "let wasi = g.items", f"call_act({v}[f%2], g, f)"]+(change() if chance(0.5) else [])+[look("wasi")]
        if "fail" in on:  # an error ends the loop in the middle of a round
            v = self.name("may")
            n, m = ri(2, 9), ri(3, 9)
            b1 = heads(change())
            b2 = heads(["let was = g.items"]+change())
            b3 = heads(change()+[look("was")])
            helpers()
            src.extend([f"fn {v}(g: CallG, f: int) -> int! {{"]+named_write(b1, False, 1)+[f"\tif f%{m} == {m-1} {{ fail(\"stop\") }}", "\treturn 1", "}", f"fn {v}k(g: CallG, n: int) -> int! {{", "\tfor f in 0..n {"]+named_write(b2, False, 2)
                       + [f"\t\tlet c = {v}(g, f)?", "\t\tcall_add(g, c)"]+named_write(b3, False, 2)+["\t}", "\treturn 1", "}"])
            py.extend([f"def {v}(g, f):"]+named_write(b1, True, 1)+[f"\tif f%{m} == {m-1}:", "\t\treturn None", "\treturn 1", f"def {v}k(g, n):", "\tfor f in range(n):"]+named_write(b2, True, 2)
                      + [f"\t\tc = {v}(g, f)", "\t\tif c is None:", "\t\t\treturn 7", "\t\tcall_add(g, c)"]+named_write(b3, True, 2)+["\treturn 1"])
            body += [f"#fl call_add(g, {v}k(g, {n}) ?? 7)", f"#py call_add(g, {v}k(g, {n}))"]
        if "two" in on:
            body += [f"let both = {made()}", "call_put(g, both)", "call_put(h, both)"]+call("h")+call()
        if chance(0.6):
            body += hold() if not on & {"early"} else more()
        if chance(0.15):
            body += [("if f%4 == 3 {", None, ["continue"])]+call()
        body += looks+["let junk = hold_big(f, 20)", "call_add(g, len(junk))"]
        helpers()
        k = (f"for f in 0..{rounds} {{", f"for f in range({rounds}):", body)
        main = ["let g = call_g(i)", "let h = call_g(i+50)", "let first = g.items", "let fr = g.rec", "var last = g.other"]+([k] if chance(0.7) else [("for o in 0..3 {", "for o in range(3):", ["let ow = g.items", k, look("ow")])])
        if chance(0.3):
            main += [k]
        main += ["let waste = hold_big(i, 200)", "let t = call_sum(g)+call_sum(h)*long(3)+hold_sum(first)+call_rsum(fr)+hold_sum(last)+long(len(waste))"]
        main = heads(main)
        world = named_world()
        world.update(call_world(world))
        exec("\n".join(py+["def it(i):"]+named_write(main, True, 1)+["\treturn t"]), world)
        right = [world["it"](i) for i in range(2)]
        self.extra += src+[f"fn {base}(i: int) -> int {{"]+named_write(main, False, 1)+[f"\tlet right = [{', '.join(f'((long({w >> 30})<<30) | long({w & ((1 << 30)-1)}))' for w in right)}]", "\treturn match t == right[i] { true => 0, false => 1 }", "}"]
        if hosted:
            return self.host(base, 2, 0)
        self.emit(f"let {base}t = {base}(0)+{base}(1)")  # parts of parallel code may not call such function values
        self.emit(f"print({base}t)")
        self.emit(f"if {base}t != 0 {{ print(\"SELFCHECK failed\") }}")

    def walk_stmt(self):
        """Walks over the keys of a map whose body does anything to the map: keys removed, put back and added until the table
        grows, values replaced and changed in place, another map under the name, walks inside of walks, copies. Keys are
        made anew, so equal texts have different addresses. Python runs the same lines on dicts, which keep the same order."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        kt, vt = pick(["str", "str", "int"]), pick(["int", "int", "str", "arr", "rec"])
        ty = {"int": "int", "str": "str", "arr": "[int]", "rec": "WalkV"}[vt]
        K, V = f"{kt}_{vt}", vt
        mt = f"{{{kt}: {ty}}}"
        text = 'fn walk_text(i: int) -> str { return "value "+str(i) }'
        if text not in self.extra:
            self.extra += [text, "struct WalkV {", "\tn: int", "\ts: str", "}", 'fn walk_key_str(i: int) -> str { return "key "+str(i) }', "fn walk_key_int(i: int) -> int { return i*7919-100 }",
                           'fn walk_id_str(k: str) -> int { return int(split(k, " ")[1]) }', "fn walk_id_int(k: int) -> int { return (k+100)/7919 }",
                           "fn walk_num_int(v: int) -> int { return v }", "fn walk_num_str(v: str) -> int { return len(v)*7+int(split(v, \" \")[1])%1000 }", "fn walk_num_arr(v: [int]) -> int { return len(v)*7+v[0]+v[len(v)-1] }", "fn walk_num_rec(v: WalkV) -> int { return v.n+len(v.s) }"]
        new = {"int": "E", "str": "walk_text(E)", "arr": "[E, 2]", "rec": "WalkV ⟦n≔E, s≔walk_text(E)⟧"}[vt]
        if f"struct WalkB_{K} {{" not in self.extra:
            self.extra += [f"struct WalkB_{K} {{", f"\tm: {mt}", f"\to: {mt}", "}", f"fn walk_new_{K}(i: int) -> {ty} {{ return {new.replace('E', 'i').replace('⟦', '{ ').replace('⟧', ' }').replace('≔', ': ')} }}",
                           f"fn walk_fill_{K}(n: int, back: bool) -> {mt} {{", f"\tlet m: {mt} = {{}}", "\tfor i in 0..n {", "\t\tlet j = match back { true => n-1-i, false => i }", f"\t\tm[walk_key_{kt}(j)] = walk_new_{K}(j)", "\t}", "\treturn m", "}",
                           f"fn walk_sum_{K}(m: {mt}) -> int {{", "\tvar s = len(m)", f"\tfor k in keys(m) {{ s = (s*31+walk_id_{kt}(k)*7+walk_num_{V}(m[k]))%1000003 }}", "\treturn s", "}"]
        key = lambda x: f"walk_key_{kt}({x})"
        const = lambda: f'"key {ri(0, 12)}"' if kt == "str" else str(ri(0, 12)*7919-100)
        num = lambda x: f"walk_num_{V}({x})"
        val = lambda x: new.replace("E", f"({x})") if chance(0.6) else f"walk_new_{K}({x})"
        field, size = chance(0.35), pick([3, 5, 7, 8, 9, 15, 16, 17, 30, 60, 130])
        M, O = ("b.m", "b.o") if field else ("m", "o")
        swaps = chance(0.5)
        fns = []
        ids = self.name("walk")

        def inplace(m, k):
            return {"int": pick([f"{m}[{k}] += c", f"{m}[{k}] = {m}[{k}]*2%1000"]), "str": f'{m}[{k}] += " x"', "arr": pick([f"push({m}[{k}], c)", f"{m}[{k}][0] += 1"]), "rec": pick([f"{m}[{k}].n += 3", f"{m}[{k}].s = walk_text(c)"])}[vt]

        def other():
            return pick([key("c+1"), key("c-1" if kt == "int" else "c+2"), key(f"c*5%{size}"), key(f"(c+{ri(1, 9)})%{size}"), const()])

        def one(m, k, depth):
            """(lines) something done with map m in the round of key k"""
            v, j = self.name("v"), self.name("j")
            safe = lambda b: (f"if has({m}, {k}) {{", None, b)
            c = pick(["read", "read", "change", "change", "replace", "remove", "remove other", "put back", "grow", "add", "nested", "call", "closure", "copy", "swap", "swap", "swap", "walk other", "next", "empty"])
            if c == "read":
                return [safe([f"s = (s*31+{num(f'{m}[{k}]')})%1000003"])]
            if c == "change":
                return [safe([inplace(m, k), f"s = (s*31+{num(f'{m}[{k}]')})%1000003"])]
            if c == "replace":
                return [f"{m}[{k}] = {val('c+s%50')}"]
            if c == "remove":
                return [(f"if c%{ri(1, 4)} == 0 {{", None, [f"remove({m}, {k})"])]
            if c == "remove other":
                return [f"remove({m}, {other()})"]
            if c == "put back":
                return [safe([f"let {v} = {m}[{k}]", f"remove({m}, {k})", f"{m}[{k}] = {v}", f"s = (s*31+{num(f'{m}[{k}]')})%1000003"])]
            if c == "grow":
                g = pick([1, 2, 9, 40])
                return [(f"if len({m}) < 300 {{", None, [(f"for {j} in 0..{g} {{", f"for {j} in range({g}):", [f"{m}[{key(f'1000+c*{g}+{j}')}] = {val(f'c+{j}')}"])])]
            if c == "add":
                return [f"{m}[{other()}] = {val('c')}"]
            if c == "nested" and depth < 1:
                return [(f"if len({m}) < 70 {{", None, [(f"for {j} in keys({m}) {{", None, one(m, j, 1)+(one(m, k, 1) if chance(0.5) else [])+[(f"if has({m}, {j}) {{", None, [f"s = (s*31+{num(f'{m}[{j}]')})%1000003"])])])]
            if c == "walk other" and depth < 1:
                n = O if m == M else M
                return [(f"for {j} in keys({n}) {{", None, one(n, j, 1)+[(f"if has({m}, {j}) {{", None, [f"s = (s*31+{num(f'{m}[{j}]')})%1000003"])])]
            if c == "call" and fns:
                return [f"{pick(fns)}({m}, {k}, c)"]
            if c == "closure" and not (swaps and not field):
                return [safe([f"let {v} = map([1, 2, 3], x => x+{num(f'{m}[{k}]')})", f"s = (s*31+{v}[2])%1000003"])]
            if c == "copy":
                return [(f"if len(all) < 6 {{", None, [f"let {v} = copy({m})"]+[one(pick([m, v]), k, 2)[0]]+[f"push(all, walk_sum_{K}({v}))", f"{v}[{key('c+500')}] = {val('c')}", f"remove({v}, {k})", f"push(all, walk_sum_{K}({v}))"])]
            if c == "swap" and swaps and m in (M, O) and not inside[0]:
                return [pick([f"{m} = walk_fill_{K}({size}, {pick(['true', 'false'])})", f"{m} = walk_fill_{K}({pick([size, ri(1, 20)])}, {pick(['true', 'false'])})", f"{m} = copy({m})", f"let {v} = {M}\n{M} = {O}\n{O} = {v}"]), (f"if has({m}, {k}) {{", None, [f"s = (s*31+{num(f'{m}[{k}]')})%1000003"])]
            if c == "next" and not inside[0]:
                return [(f"if c%{ri(3, 6)} == 2 {{", None, ["continue"])]
            if c == "empty" and chance(0.3):
                return [(f"if c == {ri(1, size)} {{", None, [(f"for {j} in keys({m}) {{", None, [f"remove({m}, {j})"])])]
            return [safe([f"s = (s*31+{num(f'{m}[{k}]')})%1000003"])]

        def heads(v):
            out = []
            for l in v:
                if isinstance(l, tuple):
                    out.append((l[0], l[1] or re.sub(r" \{$", ":", l[0]), heads(l[2])))
                else:
                    out += l.split("\n")
            return out
        src, py, inside = [], [], [True]
        for _ in range(ri(0, 2)):
            f = self.name("touch")
            body = heads(["var s = 1", "let all: [int] = []"]+[x for _ in range(ri(1, 2)) for x in one("a", "k", 1) if not (isinstance(x, tuple) and x[2] == ["continue"])])
            src += [f"fn {f}(a: {mt}, k: {kt}, c: int) {{"]+named_write(body, False, 1)+["}"]
            py += [f"def {f}(a, k, c):"]+named_write(body, True, 1)
            fns.append(f)
        inside[0] = False
        main = [f"let b = WalkB_{K} ⟦m≔walk_fill_{K}({size}, false), o≔walk_fill_{K}({pick([size, 4])}, {pick(['true', 'false'])})⟧"] if field else [f"{'var' if swaps else 'let'} m = walk_fill_{K}({size}, {pick(['true', 'false'])})", f"{'var' if swaps else 'let'} o = walk_fill_{K}({pick([size, 4])}, true)"]
        main += ["var s = i", "var c = 0", "let all: [int] = []"]
        for _ in range(pick([1, 2, 3])):
            m = pick([M, M, O])
            k = self.name("k")
            body = [x for _ in range(ri(1, 4)) for x in one(m, k, 0)]
            main += [(f"for {k} in keys({m}) {{", None, ["c += 1"]+body)]
            if chance(0.4):
                main += [f"push(all, walk_sum_{K}(copy({m})))"]
            if chance(0.2):  # an empty table with room, and its copy
                e = self.name("e")
                main += [f"let {e} = copy({m})", (f"for {k}x in keys({e}) {{", None, [f"remove({e}, {k}x)"]), f"let {e}c = copy({e})", f"{e}c[{key('3')}] = {val('4')}", f"push(all, walk_sum_{K}({e}c)+len({e}))"]
        main += [f"var t = (s*31+walk_sum_{K}({M}))%1000003", f"t = (t*31+walk_sum_{K}({O}))%1000003", ("for x in all {", None, ["t = (t*31+x)%1000003"])]
        main = heads(main)
        world = walk_world(vt, kt, K)
        exec("\n".join(py+["def it(i):"]+named_write(main, True, 1)+["\treturn t"]), world)
        right = [world["it"](i) for i in range(2)]
        self.extra += src+[f"fn {ids}(i: int) -> int {{"]+named_write(main, False, 1)+[f"\tlet right = {right}", "\treturn match t == right[i] { true => 0, false => 1 }", "}"]
        self.host(ids, 2, 0)

    def texts_stmt(self):
        """Texts of the lengths at which the runtime changes how it keeps them, made in a round (read from a file, built
        with +=, joined, cut, replaced) and kept by something older than the loop, which goes on afterwards. Every byte
        is compared after the loop."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        if "struct TxHold {" not in self.extra:
            self.extra += ["struct TxHold {", "\ts: str", "\tl: [str]", "}", "enum TxE {", "\tNo", "\tOne(str)", "}",
                           "fn tx_byte(i: int, k: int) -> int { return 97+(i*7+i/26+k)%26 }",
                           "fn tx_add(n: int, k: int) -> str {", '\tvar s = ""', "\tfor i in 0..n { s += chr(tx_byte(i, k)) }", "\treturn s", "}",
                           "fn tx_join(n: int, k: int) -> str { return join(map(range(0, n), i => chr(tx_byte(i, k))), \"\") }",
                           "fn tx_after(n: int, k: int) -> str {", "\tvar s = tx_add(5000, k)", "\ts = tx_add(n, k)", "\treturn s", "}",
                           "fn tx_cut(n: int, k: int) -> str {", "\tvar s = tx_add(n+3000, k)", "\ts = s[0..n]", "\treturn s", "}",
                           "fn tx_clear(n: int, k: int) -> str {", "\tvar s = tx_add(5000, k)", '\ts = ""', "\tfor i in 0..n { s += chr(tx_byte(i, k)) }", "\treturn s", "}",
                           "fn tx_chan(n: int, k: int) -> str {", "\tlet c: chan[str] = channel(1)", "\tsend(c, tx_add(n, k))", '\treturn receive(c)??""', "}",
                           "fn tx_par(n: int, k: int) -> str {", "\tparallel {", "\t\tlet a = tx_add(n, k)", "\t\tlet b = tx_add(n+1, k)", "\t}", "\treturn [b, a][1]", "}",
                           "fn tx_same(s: str) -> str { return s }", "fn tx_read(p: str) -> str {", "\tlet d = read_file(p)", "\treturn d", "}",
                           "fn tx_bad(s: str, n: int, k: int) -> int {", "\tif len(s) != n { return 1 }", "\tfor i in 0..n { if s[i] != tx_byte(i, k) { return 1 } }", "\treturn 0", "}"]
        h = self.name("tx")
        near = lambda: max(0, pick([0, 30, 1000, 2040, 2048, 4000, 4000, 4000, 4076, 4096, 4096, 8190, 65536]) + ri(-12, 12)) if chance(0.7) else pick([20, 42, 86, 174, 350, 702, 1406, 2814, 5630, 11262]) + ri(-1, 2)  # where += takes a larger block
        size = near()
        sizes = [size] if chance(0.5) else [near() for _ in range(3)]
        sizes = [n if n < 20000 else n // (1 if len(sizes) == 1 else 16) for n in sizes]
        rounds = ri(3, 12) if max(sizes) > 20000 else pick([8, 20, 40, 60])
        files = chance(0.5)
        setup = [f"let sizes = {sizes}"]
        make = ["tx_add(n, r)", "tx_add(n, r)", "tx_join(n, r)", "tx_after(n, r)", "tx_cut(n, r)", "tx_clear(n, r)", "tx_chan(n, r)", "tx_par(n, r)", "wait(spawn tx_add(n, r))", "freeze([tx_add(n, r)])[0]", "tx_same(tx_add(n, r))", "tx_add(n+9, r)[0..n]", 'tx_add(n, r)+""', "tx_add(n/2, r)+tx_add(n, r)[n/2..]", '$"{tx_add(n, r)}"',
                'replace(tx_add(n, r), "#", "")', "lower(upper(tx_add(n, r)))", 'split(tx_add(n, r)+";x", ";")[0]', 'trim(" "+tx_add(n, r)+" ")']
        if files:
            self.uses.add("fs")
            setup += ["let dir = fs.temp_dir()??\"\"", f"for r in 0..{rounds} {{ write_file(dir+\"/\"+str(r), tx_add(sizes[r%len(sizes)], r)) }}"]
            make = ['read_file(dir+"/"+str(r))', 'read_file(dir+"/"+str(r))', 'tx_read(dir+"/"+str(r))', 'tx_same(read_file(dir+"/"+str(r)))']
        keeps = {  # what holds the text: before the loop, the store, the text of round r after the loop
            "push": ("let v1: [str] = []", "push(v1, d)", "v1[r]"), "item": (f'let v2 = array({rounds}, "")', "v2[r] = d", "v2[r]"),
            "value": ("let m1: {int: str} = {}", "m1[r] = d", "m1[r]"), "field": ("let v3: [TxHold] = []", 'push(v3, TxHold { s: d, l: [] })', "v3[r].s"),
            "inner": ("let v4: [TxHold] = []", 'push(v4, TxHold { s: "", l: ["x", d] })', "v4[r].l[1]"), "set": (f'let v5 = map(range(0, {rounds}), i => TxHold {{ s: "", l: [] }})', "v5[r].s = d", "v5[r].s"),
            "enum": ("let v6: [TxE] = []", "push(v6, TxE.One(d))", None), "key": ("let m2: {str: int} = {}", "if n > 40 { m2[d] = r }", None), "nest": ("let v7: [[str]] = []", "push(v7, [d, d])", "v7[r][1]")}
        used = self.r.sample(list(keeps), ri(1, 3))
        body = [f"let n = sizes[r%len(sizes)]"]
        body.append(f"let d = {pick(make)}" if chance(0.8) else f"var d = {pick(make)}")
        if body[-1].startswith("var"):  # a long value, then a short one in the same variable
            body[-1:] = ["var d = tx_add(6000, r)", "d = " + pick(make)]
        body += [keeps[k][1] for k in used]
        if chance(0.5):
            body.append("if tx_bad(d, n, r) > 0 { bad++ }")
        if chance(0.4):
            body.append("let junk = map(range(0, 20), i => tx_add(i*11, r))")
        after = []
        for k in used:
            if keeps[k][2]:
                after.append(f"for r in 0..{rounds} {{ bad += tx_bad({keeps[k][2]}, sizes[r%len(sizes)], r) }}")
            elif k == "enum":
                after += [f"for r in 0..{rounds} {{", "\tmatch v6[r] {", "\t\tNo => { bad++ }", "\t\tOne(s) => { bad += tx_bad(s, sizes[r%len(sizes)], r) }", "\t}", "}"]
            else:
                after.append("for s in keys(m2) { bad += tx_bad(s, sizes[m2[s]%len(sizes)], m2[s]) }")
        self.extra += [f"fn {h}(k: int) -> int {{"] + ["\t" + l for l in setup + [keeps[k][0] for k in used] + ["var bad = k-k"]] + [f"\tfor r in 0..{rounds} {{"] + ["\t\t" + l for l in body] + ["\t}", "\tlet waste = map(range(0, 300), i => tx_add(i%90, i))"]
        self.extra += ["\t" + l for l in after] + (['\tbad += tx_gone(dir)??0'] if files else []) + ["\treturn bad+len(waste)-300", "}"]
        if files and "fn tx_gone(dir: str) -> int! {" not in self.extra:
            self.extra += ["fn tx_gone(dir: str) -> int! {", "\tfs.remove(dir)?", "\treturn 0", "}"]
        self.host(h, ri(1, 3), 0)

    def nest_stmt(self):
        """Two to four nested loops: a text made at one level grows at deeper ones, is stored in lists, maps and fields of
        any older level, and is cleared in between. What was stored is compared byte by byte when its holder ends."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        if "fn nt_part(s: str, n: int, k: int) -> str {" not in self.extra:
            self.extra += ["struct NtHold {", "\ts: str", "\tl: [str]", "\tn: [int]", "\tk: [int]", "}",
                           "fn nt_hold() -> NtHold { return NtHold { s: \"\", l: [], n: [], k: [] } }", "fn nt_byte(i: int, k: int) -> int { return 97+(i*7+i/26+k)%26 }",
                           "fn nt_part(s: str, n: int, k: int) -> str {", '\tvar t = ""', "\tfor i in len(s)..len(s)+n { t += chr(nt_byte(i, k)) }", "\treturn t", "}",
                           "fn nt_grow(s: str, n: int, k: int) -> str { return s+nt_part(s, n, k) }",
                           "fn nt_bad(s: str, n: int, k: int) -> int {", "\tif len(s) != n { return 1 }", "\tfor i in 0..n { if s[i] != nt_byte(i, k) { return 1 } }", "\treturn 0", "}",
                           "fn nt_all(v: [str], n: [int], k: [int]) -> int {", "\tif len(v) != len(n) { return 1 }", "\tvar bad = 0", "\tfor i in 0..len(v) { bad += nt_bad(v[i], n[i], k[i]) }", "\treturn bad", "}",
                           "fn nt_map(m: {int: str}, n: [int], k: [int]) -> int {", "\tif len(m) != len(n) { return 1 }", "\tvar bad = 0", "\tfor i in 0..len(n) { bad += nt_bad(m[i], n[i], k[i]) }", "\treturn bad", "}"]
        h, depth = self.name("nt"), pick([2, 2, 3])
        counts = [ri(2, 7) for _ in range(depth)]
        step = pick([1, 3, 20, 100, 500, 700, 1000, 1990, 2500, 4000, 5000])
        while step * counts[-1] * counts[0] * (counts[1] if depth == 3 else 1) * counts[-1] > 3000000:
            step //= 2
        top = [[] for _ in range(depth + 1)]  # lines at the start, in the middle (before the inner loop), behind it and at the end
        pre, post, end = [[] for _ in top], [[] for _ in top], [[] for _ in top]
        texts = []
        for q in range(pick([1, 1, 2])):
            t = ri(0, depth - 1)
            s = f"s{q}"
            texts.append((s, t))
            top[t] += [f'var {s} = ""', f"var k{q} = {'+'.join([f'r{i}*{i + 3}' for i in range(t)] or ['1'])}"]
            g = ri(t + 1, depth)
            grow = pick([f"{s} += nt_part({s}, {step}, k{q})", f"{s} += nt_part({s}, {step}, k{q})", f"{s} = nt_grow({s}, {step}, k{q})", f"for i in len({s})..len({s})+{step} {{ {s} += chr(nt_byte(i, k{q})) }}"])
            pre[g].append(grow)
            if g > t + 1 and chance(0.4):
                pre[g - 1].append(grow)
            if chance(0.4):  # cleared and built again, with other bytes
                c = ri(t + 1, depth)
                post[c] += [f"if (r{c - 1}+{ri(0, 2)})%{ri(2, 3)} == 0 {{", f'\t{s} = {pick([chr(34) * 2, chr(34) * 2, f"{s}[0..0]"])}', f"\tk{q} += 5", "}"]
        for q in range(ri(1, 4)):
            c, (s, t) = ri(0, depth - 1), pick(texts)
            k, at, v = "k" + s[1:], ri(max(c, t) + (max(c, t) < depth and chance(0.9)), depth), f"v{q}"
            at = max(at, c, t, 1)
            x = pick([s, s, s, s, f"{s}[0..len({s})]", f"{s}+\"\""])
            note = [f"push({v}.n, len({s}))", f"push({v}.k, {k})"]
            top[c].append(f"let {v} = nt_hold()")
            kind = pick(["push", "push", "map", "field", "kept"])
            if kind == "push":
                lines, e = [f"push({v}.l, {x})"] + note, f"bad += nt_all({v}.l, {v}.n, {v}.k)"
            elif kind == "map":
                top[c].append(f"let m{q}: {{int: str}} = {{}}")
                lines, e = [f"m{q}[len({v}.n)] = {x}"] + note, f"bad += nt_map(m{q}, {v}.n, {v}.k)"
            elif kind == "field":
                lines, e = [f"{v}.s = {x}"] + note, f"if len({v}.n) > 0 {{ bad += nt_bad({v}.s, {v}.n[len({v}.n)-1], {v}.k[len({v}.k)-1]) }}"
            else:  # through a variable of the round
                lines, e = [f"let u{q} = {x}", f"push({v}.l, u{q})"] + note, f"bad += nt_all({v}.l, {v}.n, {v}.k)"
            (pre if chance(0.7) else post)[at] += lines
            end[c].append(e)
        if chance(0.5):
            post[depth].append("let junk = map(range(0, 12), i => str(i*r0)+\"j\")")
        body = []
        for level in range(depth + 1):
            tab = "\t" * (level + 1)
            body += [tab + l for l in top[level] + pre[level]]
            if level < depth:
                body.append(tab + f"for r{level} in 0..{counts[level]} {{")
        for level in range(depth, -1, -1):
            tab = "\t" * (level + 1)
            body += [tab + l for l in post[level] + (["let waste = map(range(0, 200), i => nt_part(\"\", i%90, i))", "bad += len(waste)-200"] if level == 0 else []) + end[level]]
            if level:
                body.append("\t" * level + "}")
        self.extra += [f"fn {h}(q: int) -> int {{", "\tvar bad = q-q"] + body + ["\treturn bad", "}"]
        self.host(h, ri(1, 3), 0)

    def counted_stmt(self):
        """Numbers that wrap in `unchecked` and stop in `checked`. Python computes every expected value itself; the wrapped
        ones then serve as index, slice bound, loop bound, size, shift count and divisor, inside and behind the block."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        BITS = {"int": 32, "long": 64, "u64": 64, "i128": 128, "u128": 128}
        def wrap(v, t):
            v &= (1 << BITS[t]) - 1
            return v - (1 << BITS[t]) if t[0] != "u" and v >> (BITS[t] - 1) else v
        fits = lambda v, t: wrap(v, t) == v
        h = self.name("wr")
        def value(t):
            lo, hi = (0, (1 << BITS[t]) - 1) if t[0] == "u" else (-(1 << (BITS[t] - 1)), (1 << (BITS[t] - 1)) - 1)
            return pick([lo, hi, lo + ri(0, 3), hi - ri(0, 3), ri(0, 70), ri(0, 70), hi // 2 + ri(-2, 2), hi // 31, min(hi, 1 << ri(0, BITS[t] - 2)), ri(lo, hi)] + ([-ri(1, 9)] if lo else []))
        vars_ = [(f"p{i}", t, value(t)) for i, t in enumerate(["int", "int", "int"] + [pick(list(BITS)) for _ in range(3)])]
        class Stop(Exception):
            pass
        def expr(t, d, mode, vs):
            """text and value of an expression of type t; what does not fit wraps, or ends the program"""
            here = [(n, v) for n, u, v in vs if u == t]
            if d == 0 or chance(0.15):
                return pick(here) if here and chance(0.85) else (lambda k: (f"{t}({k})" if t != "int" else str(k), k))(ri(0, 99))
            def fit(v):
                if mode == "unchecked" or (mode is None and t != "int"):
                    return wrap(v, t)
                if not fits(v, t):
                    raise Stop()
                return v
            c = ri(0, 11)
            if c < 8:
                op = pick("+-*+-*/%&|^<>")
                a, x = expr(t, d - 1, mode, vs)
                if op in "<>":
                    k = ri(-3, 40)
                    ks, kv = (str(k), k) if chance(0.5) else expr("int", d - 1, mode, vs)
                    n = kv & (BITS[t] - 1)
                    return (f"({a}<<({ks}))", wrap(x << n, t)) if op == "<" else (f"({a}>>({ks}))", x >> n)
                b, y = expr(t, d - 1, mode, vs)
                if op in "/%":
                    if y == 0 or (t[0] != "u" and y == -1 and x == -(1 << (BITS[t] - 1))):
                        return f"({a}^{b})", x ^ y
                    q = abs(x) // abs(y) * (1 if (x < 0) == (y < 0) else -1)
                    return (f"({a}/{b})", q) if op == "/" else (f"({a}%{b})", x - q * y)
                if op in "&|^":
                    return f"({a}{op}{b})", {"&": x & y, "|": x | y, "^": x ^ y}[op]
                return f"({a}{op}{b})", fit({"+": x + y, "-": x - y, "*": x * y}[op])
            if c == 8 and t[0] != "u":
                a, x = expr(t, d - 1, mode, vs)
                return (f"abs({a})", fit(abs(x))) if chance(0.5) else (f"(-{a})", fit(-x))
            if c == 9:
                f = pick([u for u in BITS if u != t])
                # ints in `long(a*b)` are computed as longs, and so on; in a call of its own the argument has only its own type
                inner = pick(["unchecked", "checked"])
                a, x = expr(f, d - 1, inner, vs)
                a = f"{inner}({a})"
                if mode != "unchecked" and not fits(x, t) and (mode == "checked" or t == "int" or (t == "long" and BITS[f] == 128)):
                    raise Stop()
                return f"{t}({a})", wrap(x, t)
            m = pick(["unchecked", "unchecked", "checked"])
            if c == 10 and t in ("long", "i128"):  # what the call gives is an int, and only then becomes wider
                b, y = expr(t, d - 1, mode, vs)
                a, x = expr("int", d - 1, m, [v for v in vs if v[1] == "int"])
                op = pick("+-")
                return f"({b}{op}{m}({a}))", fit(y + x if op == "+" else y - x)
            a, x = expr(t, d - 1, m, vs)
            if chance(0.3):  # more brackets, outside or inside
                return pick([(f"({m}({a}))", x), (f"{m}(({a}))", x)])
            return f"{m}({a})", x
        def good(t, d, mode, vs):
            for _ in range(30):
                try:
                    return expr(t, d, mode, vs)
                except Stop:
                    pass
            return "7" if t == "int" else f"{t}(7)", 7
        def lit(v, t):
            """a literal of any size: put together from pieces of 30 bits"""
            if t == "int":
                return str(v) if v > -(1 << 31) else "(-2147483647-1)"
            u, parts = v & ((1 << BITS[t]) - 1), []
            for at in range(0, BITS[t], 30):
                if u >> at & 0x3fffffff:
                    parts.append(f"({t}({u >> at & 0x3fffffff})<<{at})")
            return "(" + "|".join(parts or [f"{t}(0)"]) + ")"
        body, vs = [], list(vars_)
        test = lambda n, v, t: f"if {n} != {lit(v, t)} {{ bad++ }}"
        for q in range(ri(3, 7)):  # values, as expressions and as statements of a block
            t, m, n = pick(["int", "int", "int", "long", "u64", "i128", "u128"]), pick(["unchecked", "unchecked", "checked", None]), f"x{q}"
            x, v = good(t, ri(1, 4), m, vs)
            if m and chance(0.5):
                body += [f"var {n}: {t} = {'int' != t and t + '(0)' or '0'}", f"{m} {{", f"\t{n} = {x}"]
                if m == "unchecked" and chance(0.6):
                    y, w = good(t, 1, m, vs)
                    op = pick("+-*")
                    v = wrap({"+": v + w, "-": v - w, "*": v * w}[op], t)
                    body.append(f"\t{n} {op}= {y}")
                    if chance(0.3):
                        v = wrap(v + 1, t)
                        body.append(f"\t{n}++")
                body.append("}")
            else:
                body.append(f"let {n}: {t} = " + (f"{m}({x})" if m and t == "int" else f"{t}({m}({x}))" if m else x))
            body.append(test(n, v, t))
            vs.append((n, t, v))
        for q in range(ri(0, 2)):
            t, m = pick(["long", "i128"]), pick(["unchecked", "checked"])
            x, v = good("int", ri(1, 3), m, [u for u in vs if u[1] == "int"])
            body += [f"let l{q}: {t} = {m}({x})", test(f"l{q}", v, t)]
        ints = [(n, v) for n, t, v in vs if t == "int"]
        size = pick([1, 7, 16, 64, 100])
        body.append(f"let a = map(range(0, {size}), i => i*3+1)")
        fatal = None
        for q in range(ri(2, 5)):  # what the wrapped values are used for
            n, v = pick(ints)
            st, n2, v2 = pick([1, 3, 1 << 30, (1 << 31) - 1, -1, -(1 << 30), 0x9E3779B]), *pick(ints)
            k = ri(0, 14)
            if k <= 2:  # walks over the end of int
                rounds, j, t, hits = pick([5, 40, 300]), v, 0, 0
                for r in range(rounds):
                    if 0 <= j < size:
                        t += j * 3 + 1
                        hits += 1
                    j = wrap(j + st, "int")
                cond = pick([f"j{q} >= 0 && j{q} < len(a)", f"j{q} >= 0 && j{q} < {size}", f"!(j{q} < 0 || j{q} >= len(a))"])
                step = pick([f"unchecked {{ j{q} += {st} }}", f"j{q} = unchecked(j{q}+{st})", f"unchecked {{ j{q} = j{q}+{st} }}"])
                body += [f"var j{q} = {n}", f"var t{q}: long = 0", f"for r in 0..{rounds} {{", f"\tif {cond} {{ t{q} += a[j{q}] }}", f"\t{step}", "}", test(f"t{q}", t, "long"), test(f"j{q}", j, "int")]
            elif k == 3:  # the sum of a loop wraps
                rounds, j = pick([3, 50, 1000]), v
                mul = pick([31, 33, 65599, -7])
                for r in range(rounds):
                    j = wrap(j * mul + r, "int")
                inner = f"j{q} = j{q}*{mul}+r"
                body += [f"var j{q} = {n}"] + ([f"for r in 0..{rounds} {{ unchecked {{ {inner} }} }}"] if chance(0.5) else ["unchecked {", f"\tfor r in 0..{rounds} {{ {inner} }}", "}"]) + [test(f"j{q}", j, "int")]
            elif k == 4:  # what holds for numbers that do not wrap must not be assumed
                up, down = int(wrap(v + 1, "int") > v), int(wrap(v - v2, "int") < 0)
                body += [f"if unchecked({n}+1) > {n} != {'true' if up else 'false'} {{ bad++ }}".replace(f"unchecked({n}+1) > {n}", f"(unchecked({n}+1) > {n})"), f"if (unchecked({n}-{n2}) < 0) != {'true' if down else 'false'} {{ bad++ }}"]
                dbl = wrap(v * 2, "int")
                body += [f"let d{q} = unchecked({n}*2)", f"if d{q}%2 != 0 {{ bad++ }}", test(f"d{q}/2", abs(dbl) // 2 * (1 if dbl >= 0 else -1), "int")]
            elif k == 5:  # the low bits as an index
                m = 1
                while m * 2 <= size:
                    m *= 2
                i = wrap(v * 31 + v2, "int") & (m - 1)
                body.append(test(f"a[unchecked({n}*31+{n2})&{m - 1}]", i * 3 + 1, "int"))
            elif k == 6:  # small items keep the low bits
                t, b, sg = pick([("u8", 8, 0), ("i8", 8, 1), ("u16", 16, 0), ("i16", 16, 1), ("u32", 32, 0)])
                low = (v + 1) & ((1 << b) - 1)
                low = low - (1 << b) if sg and low >> (b - 1) else low
                body += [f"let b{q}: [{t}] = array(3, 0)", f"unchecked {{ b{q}[1] = {n}+1 }}", f"if long(b{q}[1]) != {lit(low, 'long')} || b{q}[0] != 0 || b{q}[2] != 0 {{ bad++ }}"]
            elif k == 7:  # a loop bound
                lo = wrap(v + v2, "int")
                hi = min(lo + ri(0, 60), (1 << 31) - 1)
                body += [f"var c{q} = 0", f"for i in unchecked({n}+{n2})..{lit(hi, 'int')} {{ c{q}++ }}", test(f"c{q}", hi - lo, "int")]
            elif k == 8:  # a function value written inside follows the block, a function that it calls does not
                body += [f"var f{q}: fn(int) -> int = x => x", f"unchecked {{ f{q} = x => x*{n}+{h}one(3) }}", test(f"f{q}({n2})", wrap(v2 * v + 4, "int"), "int")]
            elif k == 9:
                sh = wrap(v * 5 + 1, "int")
                body += [test(f"(1 << unchecked({n}*5+1))", wrap(1 << (sh & 31), "int"), "int"), test(f"(-8 >> unchecked({n}*5+1))", -8 >> (sh & 31), "int")]
            elif k in (11, 12):  # an index or slice without a test before it: right only because it wraps, or one step too far
                lo, cnt = pick([0, 5, (1 << 31) - 9, (1 << 31) - 70, -(1 << 31), -3]), ri(1, min(size, 8))
                at = ri(0, size - cnt)
                off = wrap(at - lo, "int")
                over = fatal is None and chance(0.3)
                if over:
                    off = wrap(size - cnt + 1 - lo, "int") if chance(0.5) else wrap(-1 - lo, "int")
                o, how = f"o{q}", ri(0, 3)
                lines = [f"var t{q}: long = 0"]
                if how == 0:
                    lines += [f"for i in {lit(lo, 'int')}..{lit(min(lo + cnt, (1 << 31) - 1), 'int')} {{ t{q} += a[unchecked(i+{o})] }}"]
                elif how == 1:
                    lines += ["unchecked {", f"\tfor i in {lit(lo, 'int')}..{lit(min(lo + cnt, (1 << 31) - 1), 'int')} {{ t{q} += a[i+{o}] }}", "}"]
                elif how == 2:
                    lines += [f"var k{q} = {lit(lo, 'int')}", "var m = 0", f"unchecked {{ k{q} += {o} }}", f"while m < {cnt} {{", f"\tt{q} += a[k{q}]", f"\tunchecked {{ k{q}++ }}", "\tm++", "}"]
                else:
                    lines += [f"let s{q} = unchecked({lit(lo, 'int')}+{o})", f"t{q} = sum(a[s{q}..unchecked(s{q}+{cnt})])"]
                n_ = min(cnt, (1 << 31) - 1 - lo) if how < 2 else cnt
                if over:
                    fatal = f"let {o} = {lit(off, 'int')}+len(args())\n\t" + "\n\t".join(l for x in lines for l in x.split("\n")) + f"\n\tprint(t{q})"
                else:
                    self.extra.append(f"fn {h}o{q}() -> int {{ return {lit(off, 'int')} }}") if f"fn {h}o{q}() -> int {{ return {lit(off, 'int')} }}" not in self.extra else None
                    body += [f"let {o} = {h}o{q}()"] + [l.replace("var m = 0", f"var m{q} = 0").replace("while m <", f"while m{q} <").replace("\tm++", f"\tm{q}++") for l in lines] + [test(f"t{q}", sum((at + r) * 3 + 1 for r in range(n_)), "long")]
            elif fatal is None and chance(0.5):  # the last line: the program ends with an error, the same in every mode
                w = f"unchecked({n}*{n2}+{st})"
                fatal = pick([f"print(a[{w}])", f"print(len(a[{w}..]))", f"print(len(a[0..{w}]))", f"print(sum(array({w}%1000, 1)))", f"print({n}/({w}&1))", f"a[{w}] = 1", f"print(checked({n}*{n2}*{n}))", f"var z = {n}\n\tunchecked {{ z *= {n2} }}\n\tprint(a[z]+a[z-1])",
                              f"print(sum(a[{w}&3..{w}]))", f"print(checked(long({n})*long({n2})*long({n})*long({st})))", f"print(u64({w})/u64({w}&2))"])
        params = ", ".join(f"{n}: {t}" for n, t, _ in vars_)
        self.extra += [f"fn {h}one(x: int) -> int {{ return x+1 }}", f"fn {h}f(q: int, {params}) -> int {{", "\tvar bad = q-q"] + ["\t" + l for l in body] + ["\treturn bad", "}"]
        call = ", ".join(lit(v, t) for _, t, v in vars_)
        self.extra += [f"fn {h}(q: int) -> int {{ return {h}f(q, {call}) }}"]
        self.host(h, ri(1, 3), 0)
        if fatal:
            used = [(n, t, v) for n, t, v in vs if t == "int" and re.search(rf"\b{n}\b", fatal)]
            self.extra += [f"fn {h}last(" + ", ".join(["a: [int]"] + [f"{n}: {t}" for n, t, v in used]) + ") {", "\t" + fatal, "}"]
            self.emit(f"{h}last(" + ", ".join([f"range(0, {size})"] + [lit(v, t) for n, t, v in used]) + ")")

    def limits_stmt(self):
        """The other limits of the runtime: sorts around the lengths where the method changes (200, 500, 20000), texts
        around the 64 KB of the output buffer and of the buffers for C, many of those in one call, long messages that are
        cut without splitting a character, loops of `parallel for` around the number of parts."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        h, body, c_code = self.name("lim"), [], False
        for q in range(ri(2, 4)):
            k = ri(0, 5)
            if k <= 1:
                n = max(0, pick([0, 2, 16, 24, 64, 150, 180, 200, 200, 300, 450, 500, 1000, 4096, 20000, 20000, 65536]) + ri(-2, 2))
                t, item = pick([("int", "X"), ("long", "long(X)*5_000_000_000"), ("f64", "f64(X)/8.0"), ("str", "\"k\"+str(X)"), ("u8", "(X)&255"), ("i16", "(X)%30000")])
                x = pick(["(i*7919+q)%100003", "i", f"{n}-i", "i%3", "i/7", "(i%1000*i%1000)%1009", f"i*(1-i/{max(1, n - 3)})", "5"])
                body += [f"let a{q}: [{t}] = []", f"for i in 0..{n} {{ push(a{q}, {item.replace('X', x)}) }}"]
                down = t in ("int", "long", "f64") and chance(0.4)
                body += [f"let b{q} = copy(a{q})", f"sort_by(b{q}, x => -x)" if down else pick([f"sort(b{q})", f"sort_by(b{q}, x => x)", f"sort_by(b{q}, (x, y) => x < y)"]),
                         f"if len(b{q}) != {n} {{ bad++ }}", f"for i in 1..len(b{q}) {{ if b{q}[i] {'>' if down else '<'} b{q}[i-1] {{ bad++ }} }}"]
                if t in ("int", "long"):
                    body.append(f"if sum(a{q}) != sum(b{q}) {{ bad++ }}")
                if n:
                    body += [f"print(b{q}[0])", f"print(b{q}[{n // 2}])"]
            elif k == 2:  # the output: the modes are compared
                n = max(0, pick([65536, 65536, 4096, 131072, 8192]) + ri(-3, 3))
                body += [f"print(lim_text({n - pick([0, 1, 2, 60])}, q))", f"print(\"{'x' * ri(0, 5)}\")"] + ([f"for i in 0..{pick([3, 40])} {{ print(lim_text({n}/{ri(2, 9)}+i, i)) }}"] if chance(0.5) else [])
            elif k == 3:
                c_code = True
                n = max(0, pick([0, 100, 65536, 65536, 65536]) + ri(-2, 2))
                m = pick([1, 2, 15, 16, 17, 20])
                body.append(f"if {'+'.join(f'strlen(lim_text({n + i}, q))' for i in range(m))} != {n * m + m * (m - 1) // 2} {{ bad++ }}")
            elif k == 4:
                n = max(1, pick([1, 2, 8, 62, 63, 64, 65, 126, 127, 128, 129, 1000]) + ri(-1, 1))
                body += [f"let p{q} = array({n}, 0)", f"var s{q}: long = 0", f"parallel for i in 0..{n} {{", f"\tp{q}[i] = len(lim_text(i%50, i))", f"\ts{q} += i", "}",
                         f"for i in 0..{n} {{ if p{q}[i] != i%50 {{ bad++ }} }}", f"if s{q} != {n * (n - 1) // 2} {{ bad++ }}"]
            else:  # deep values: compared, printed, copied
                d = pick([3, 14, 15, 16, 17, 18, 40, 200])
                if "struct LimNode {" not in self.extra:
                    self.extra += ["struct LimNode {", "\tn: int", "\tl: [LimNode]", "}", "fn lim_deep(d: int) -> LimNode {", "\tvar x = LimNode { n: 0, l: [] }", "\tfor i in 0..d { x = LimNode { n: i, l: [x] } }", "\treturn x", "}", "fn lim_depth(x: LimNode) -> int {", "\tif len(x.l) == 0 { return 0 }", "\treturn 1+lim_depth(x.l[0])", "}"]
                body += [f"let d{q} = lim_deep({d})", f"if lim_depth(d{q}) != {d} {{ bad++ }}", f"let c{q}: chan[LimNode] = channel(1)", f"send(c{q}, d{q})", f"if let g = receive(c{q}) {{ if lim_depth(g) != {d} {{ bad++ }} }}",
                         f"let j{q} = json.write(wait(spawn lim_deep({d})))", f"print(len(j{q}))", f"if let g = json.read(LimNode, j{q}) {{ print(lim_depth(g)) }}", f"if lim_depth(freeze(lim_deep({d}))) != {d} {{ bad++ }}"]
                self.uses.add("json")
        if "fn lim_text(n: int, k: int) -> str {" not in self.extra:
            self.extra += ["fn lim_text(n: int, k: int) -> str {", '\tvar s = ""', "\tfor i in 0..n { s += chr(97+(i*3+k)%26) }", "\treturn s", "}"]
        if c_code and "extern fn strlen(s: str) -> long" not in self.extra:
            self.extra[:0] = ['link "c"', "extern fn strlen(s: str) -> long"]
        self.extra += [f"fn {h}(q: int) -> int {{", "\tvar bad = q-q"] + ["\t" + l for l in body] + ["\treturn bad", "}"]
        self.emit(f"print({h}({ri(0, 5)}))")
        self.emit(f"if {h}(1) != 0 {{ print(\"SELFCHECK failed\") }}")
        if chance(0.2):  # the last line: a long message, cut between characters
            c, n = pick(["\u00e4", "\u20ac", "x", "\U0001F600"]), pick([155, 160, 180, 496, 498, 500, 696, 700, 2000]) + ri(-3, 1)
            self.emit("let long_text = " + f"\"{'y' * ri(0, 3)}\"+join(array({max(1, n // len(c.encode()))}, \"{c}\"), \"\")")
            self.emit(pick(['let none_in: {str: int} = {"a": 1}\n\tprint(none_in[long_text])', 'assert(long_text == "")', "print(read_file(long_text))", "print(int(long_text))"]))

    def many_stmt(self):
        """Many texts with a block of their own in one round (around 32, 64, 128 ... of them), some of them kept; blocks that
        are freed and whose addresses come again; texts that grow step by step up to some MB; rounds left by an error."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        if "fn mn_text(n: int, k: int) -> str {" not in self.extra:
            self.extra += ["struct MnHold {", "\ts: str", "\tl: [str]", "}", "fn mn_byte(i: int, k: int) -> int { return 97+(i*7+i/26+k)%26 }",
                           "fn mn_text(n: int, k: int) -> str {", '\tvar s = ""', "\tfor i in 0..n { s += chr(mn_byte(i, k)) }", "\treturn s", "}",
                           "fn mn_bad(s: str, n: int, k: int) -> int {", "\tif len(s) != n { return 1 }", "\tvar i = 0", "\twhile i < n {", "\t\tif s[i] != mn_byte(i, k) { return 1 }", "\t\ti += n > 20000 && i > 5000 && i < n-5000 ? 97 : 1".replace("n > 20000 && i > 5000 && i < n-5000 ? 97 : 1", "mn_step(i, n)"), "\t}", "\treturn 0", "}",
                           "fn mn_step(i: int, n: int) -> int {", "\tif n > 20000 && i > 5000 && i < n-5000 { return 97 }", "\treturn 1", "}"]
        h = self.name("mn")
        rounds, size = pick([2, 5, 12]), pick([2030, 2100, 3990, 4090, 5000])
        count = max(1, pick([32, 64, 64, 128, 128, 256]) + ri(-3, 4))
        every = pick([1, 2, 7, 31, count])
        pre, body, post = [f"let hold = map(range(0, {count + 1}), i => MnHold {{ s: \"\", l: [] }})", "let all: [str] = []", "let ids: [int] = []"], [], []
        long_ = f"mn_text({size}+i%5, r*100+i)"
        kind = ri(0, 3)
        if kind == 0:  # all alive to the end of the round, some kept behind it
            body += ["var now: [str] = []", f"for i in 0..{count} {{", f"\tlet s = {long_}", "\tpush(now, s)", f"\tif i%{every} == 0 {{", "\t\tpush(all, s)", "\t\tpush(ids, r*100+i)", "\t}"] + (["\thold[i].s = s"] if chance(0.6) else []) + ["}",
                     f"for i in 0..{count} {{ bad += mn_bad(now[i], {size}+i%5, r*100+i) }}"]
            if "\thold[i].s = s" in body:
                post.append(f"for i in 0..{count} {{ bad += mn_bad(hold[i].s, {size}+i%5, {rounds - 1}*100+i) }}")
        elif kind == 1:  # one variable: each block is freed, the next may get its address
            body += ['var s = ""', f"for i in 0..{count} {{", f"\ts = {long_}", f"\tif i%{every} == 0 {{", "\t\tpush(all, s)", "\t\tpush(ids, r*100+i)", "\t}", f"\thold[i%{pick([1, 3, 40])}%{count}].s = s", "}", f"bad += mn_bad(s, {size}+{count - 1}%5, r*100+{count - 1})"]
        elif kind == 2:  # grows step by step, kept now and then
            step, top = pick([700, 1900, 4001, 30000]), pick([20000, 300000, 2200000])
            rounds = 2 if top > 300000 else rounds
            step = max(step, top // 60)
            body += ['var s = ""', "var part = \"\"", f"while len(s) < {top} {{", "\tpart = \"\"", f"\tfor i in len(s)..len(s)+{step} {{ part += chr(mn_byte(i, r)) }}", "\ts += part", f"\tif len(s)/{step}%{pick([2, 5, 11])} == 0 {{", "\t\tpush(hold[r].l, s)", "\t}", "}", "hold[r].s = s"]
            post += [f"for r in 0..{rounds} {{", f"\tbad += mn_bad(hold[r].s, len(hold[r].s), r)", f"\tif len(hold[r].s) < {top} {{ bad++ }}", "\tfor t in hold[r].l { bad += mn_bad(t, len(t), r) }", "}"]
        else:  # the round ends with an error, caught outside of the loop
            stop = ri(0, count - 1)
            self.extra += [f"fn {h}try(r: int, all: [str], ids: [int]) -> int! {{", "\tvar now: [str] = []", f"\tfor i in 0..{count} {{", f"\t\tlet s = {long_}", "\t\tpush(now, s)", f"\t\tif i%{every} == 0 {{", "\t\t\tpush(all, s)", "\t\t\tpush(ids, r*100+i)", "\t\t}", f"\t\tif i == {stop} && r%2 == 1 {{ fail(s[0..9]) }}", "\t}",
                           f"\tvar bad = 0", f"\tfor i in 0..{count} {{ bad += mn_bad(now[i], {size}+i%5, r*100+i) }}", "\treturn bad", "}"]
            body += [f"match {h}try(r, all, ids) {{", "\tok(b) => { bad += b }", f"\terr(e) => {{ if r%2 != 1 || len(e) != 9 {{ bad++ }} }}", "}"]
        if kind != 2:
            post.append(f"for i in 0..len(all) {{ bad += mn_bad(all[i], {size}+ids[i]%100%5, ids[i]) }}")
        count_ok = count <= 100 or kind == 2
        lines = [f"fn {h}(q: int) -> int {{", "\tvar bad = q-q"] + ["\t" + l for l in pre] + [f"\tfor r in 0..{rounds} {{"] + ["\t\t" + l for l in body] + ["\t}", "\tlet waste = map(range(0, 60), i => mn_text(i*80, i))"] + ["\t" + l for l in post] + ["\treturn bad+len(waste)-60", "}"]
        if not count_ok:  # more than 100 in a round: the numbers of rounds lie further apart
            lines = [l.replace("r*100", "r*1000").replace(f"{rounds - 1}*100+", f"{rounds - 1}*1000+").replace("%100%5", "%1000%5") for l in lines]
            self.extra = [l.replace("r*100+", "r*1000+") if h + "try" in "".join(self.extra[max(0, j - 20):j + 1]) else l for j, l in enumerate(self.extra)]
        self.extra += lines
        self.host(h, ri(1, 3), 0)

    def edges_stmt(self):
        """Arrays and maps whose size crosses each limit of the runtime: 4096 bytes (blocks of their own), 64 KB and 128 KB
        (chunks), 2 MB (pages of the system), and each doubling of the capacity on the way. Made at once or pushed, then
        replaced, grown again, cut, copied, sent to another thread, kept; every item is compared."""
        if self.lam or self.loops:
            return self.print_stmt()
        ri, pick, chance = self.r.randint, self.pick, self.chance
        ty, size, item, same = pick([("int", 4, "i*3+k", "x == i*3+k"), ("long", 8, "long(i)*5+long(k)", "x == long(i)*5+long(k)"), ("u8", 1, "(i*7+k)&255", "x == (i*7+k)&255"), ("f64", 8, "f64(i)+f64(k)", "x == f64(i)+f64(k)"),
                                     ("str", 8, '"t"+str(i+k)', 'x == "t"+str(i+k)'), ("EdPos", 12, "EdPos { x: i, y: k, z: i+k }", "x.x == i && x.y == k && x.z == i+k"), ("EdBox", 8, 'EdBox { n: i, s: "e"+str(i+k) }', 'x.n == i && x.s == "e"+str(i+k)'),
                                     ("[int]", 8, "[i, k]", "len(x) == 2 && x[0] == i && x[1] == k")])
        edge = pick([4096, 4096, 4096, 8192, 1 << 16, 1 << 17, 1 << 20, 1 << 21] if size < 8 or ty in ("long", "f64") else [4096, 4096, 8192, 1 << 16])
        n = max(1, edge // size + pick([-2, -1, 0, 0, 1, 2]))
        small = pick([0, 1, 3, 4096 // size - 1, 4096 // size, 4096 // size + 1])
        rounds = 3 if n > 60000 else pick([4, 9, 25])
        h = self.name("edge")
        if "struct EdPos {" not in self.extra:
            self.extra += ["struct EdPos {", "\tx: int", "\ty: int", "\tz: int", "}", "struct EdBox {", "\tn: int", "\ts: str", "}"]
        self.extra += [f"struct {h}W {{", f"\ta: [{ty}]", f"\tl: [[{ty}]]", f"\tm: {{int: {ty}}}", "}",
                       f"fn {h}push(n: int, k: int) -> [{ty}] {{", f"\tlet a: [{ty}] = []", f"\tfor i in 0..n {{ push(a, {item}) }}", "\treturn a", "}",
                       f"fn {h}fill(n: int, k: int) -> [{ty}] {{", f"\tlet i = 0", f"\tlet a: [{ty}] = array(n, {item})", f"\tfor i in 0..n {{ a[i] = {item} }}", "\treturn a", "}",
                       f"fn {h}bad(a: [{ty}], n: int, k: int) -> int {{", "\tif len(a) != n { return 1 }", "\tvar bad = 0", "\tfor i in 0..n {", "\t\tlet x = a[i]", f"\t\tif !({same}) {{ bad++ }}", "\t}", "\treturn bad", "}",
                       f"fn {h}map(n: int, k: int) -> {{int: {ty}}} {{", f"\tlet m: {{int: {ty}}} = {{}}", f"\tfor i in 0..n {{ m[i] = {item} }}", "\treturn m", "}",
                       f"fn {h}mbad(m: {{int: {ty}}}, n: int, k: int) -> int {{", "\tif len(m) != n { return 1 }", "\tvar bad = 0", "\tfor i in 0..n {", "\t\tlet x = m[i]", f"\t\tif !({same}) {{ bad++ }}", "\t}", "\treturn bad", "}",
                       f"fn {h}chan(n: int, k: int) -> [{ty}] {{", f"\tlet c: chan[[{ty}]] = channel(1)", f"\tlet a = {h}push(n, k)", "\tsend(c, a)", "\treturn receive(c)??[]", "}"]
        make = lambda: pick([f"{h}push(n, r)", f"{h}push(n, r)", f"{h}fill(n, r)", f"map(range(0, n), i => {item.replace('k', 'r')})" if ty != "u8" else f"{h}fill(n, r)", f"copy({h}push(n, r))", f"{h}push(n+5, r)[0..n]", f"{h}chan(n, r)", f"wait(spawn {h}push(n, r))", f"filter({h}push(n, r), x => true)"])
        sizes = f"[{n}, {small}][r%2]" if chance(0.5) else str(n)
        body, after = [f"let n = {sizes}", f"let a = {make()}"], []
        for k in self.r.sample(["field", "list", "again", "old", "grow", "map", "cut", "item"], ri(2, 5)):
            if k == "field":
                body += ["w.a = a", f"bad += {h}bad(w.a, n, r)"]
            elif k == "list":
                body.append("push(w.l, a)")
                after.append(f"for r in 0..len(w.l) {{ bad += {h}bad(w.l[r], {sizes}, r) }}")
            elif k == "again":
                body.append(f"w.a = {make()}")
            elif k == "old":
                body[2:2] = ["let old = w.a"]
                body.append(f"if r > 0 && len(old) > 0 {{ let x = old[len(old)-1] }}")
            elif k == "grow":  # a copy goes on over the next doubling
                body += ["let g = copy(a)", "let k = r", f"for i in n..2*n+3 {{ push(g, {item}) }}", f"bad += {h}bad(g, 2*n+3 > n ? 2*n+3 : n, r)".replace("2*n+3 > n ? 2*n+3 : n", "2*n+3")]
            elif k == "map":
                mn = min(n, pick([255, 256, 257, 511, 513, 4097, 70000 if size == 4 and rounds == 3 else 1025]))
                body += [f"w.m = {h}map({mn}, r)", f"bad += {h}mbad(w.m, {mn}, r)"]
            elif k == "cut":
                body += ["let c = copy(a)", "while len(c) > n/2 { pop(c) }", f"bad += {h}bad(c, n/2, r)"] if n < 60000 else ["let c = a[0..n/2]", f"bad += {h}bad(c, n/2, r)"]
            else:
                # the last one again: what it held before must not be freed twice
                body += ["if r > 0 && len(w.l) > 0 { w.l[r-1] = copy(w.l[r-1]) }"] if chance(0.5) else [f"let keep = [a, {make()}]", f"bad += {h}bad(keep[1], n, r)"]
        if sum(l.startswith("let k = r") for l in body) and "i+k" not in item and "k" not in item:
            body.remove("let k = r")
        body.append(f"bad += {h}bad(a, n, r)")
        self.extra += [f"fn {h}(q: int) -> int {{", f"\tlet w = {h}W {{ a: [], l: [], m: {{}} }}", "\tvar bad = q-q", f"\tfor r in 0..{rounds} {{"] + ["\t\t" + l for l in body] + ["\t}", "\tlet waste = map(range(0, 900), i => [i, i])"]
        self.extra += ["\t" + l for l in after] + ["\treturn bad+len(waste)-900", "}"]
        self.host(h, ri(1, 2), 0)

    def module_stmt(self):
        c = self.r.randint(0, 11)
        s = self.flush(lambda: self.expr(STR, 1))
        if c == 0:
            self.uses.add("json")
            t = self.pick([arr(INT), arr(STR), mp(STR, INT), ("struct", self.pick(list(self.structs))), arr(F64)])
            e = self.flush(lambda: self.expr(t, 1))
            n = self.name("j")
            self.emit(f"let {n} = json.write({e})")
            self.emit(f"print({n})")
            self.emit(f"if let {n}b = json.read({tn(t)}, {n}) {{")
            self.emit(f"\tprint(json.write({n}b) == {n})")
            self.emit(f"}} else e {{")
            self.emit("\tprint(e)")
            self.emit("}")
        elif c == 1:
            self.uses.add("json")
            src = self.pick(JSONS) if self.chance(0.7) else s
            self.emit(f"if let v = json.parse({src}) {{")
            self.emit(f"\tprint(json.{self.pick(['write', 'pretty'])}(v))")
            self.emit(f"\tprint(json.write(json.at(json.get(v, \"a\"), {self.r.randint(0, 2)})))")
            self.emit("} else e {")
            self.emit("\tprint(e)")
            self.emit("}")
        elif c == 2:
            self.uses.add("csv")
            src = self.pick(CSVS) if self.chance(0.7) else s
            self.emit(f"if let rows = csv.parse({src}) {{")
            self.emit("\tfor row in rows {")
            self.emit("\t\tprint(join(row, \"|\"))")
            self.emit("\t}")
            self.emit("\tprint(csv.write(rows))")
            self.emit("} else e {")
            self.emit("\tprint(e)")
            self.emit("}")
        elif c == 3:
            self.uses.add("regex")
            p = q(self.pick(REGEXES))
            self.emit(f"for m in regex.find_all({p}, {s}) {{")
            self.emit("\tprint($\"{m.start}-{m.end}:{m.text}:{join(m.groups, \"/\")}\")" if False else "\tprint(str(m.start) + \"-\" + str(m.end) + \":\" + m.text + \":\" + join(m.groups, \"/\"))")
            self.emit("}")
            self.emit(f"print(join(regex.split({p}, {s}), \"|\"))")
        elif c == 4:
            self.uses.add("encoding")
            n = self.name("b")
            self.emit(f"let {n} = encoding.base64({s})")
            self.emit(f"print({n})")
            self.emit(f"print((encoding.from_base64({n}) ?? \"?\") == {s})")
            self.emit(f"print(encoding.from_base64_url({s}) ?? \"bad\")")
            self.emit(f"print(encoding.hex(encoding.f64_be({self.flush(lambda: self.expr(F64, 2))})))")
            self.emit(f"print(encoding.is_utf8({s}))")
        elif c == 5:
            self.uses.add("unicode")
            self.emit(f"print(join(unicode.chars({s}), \"|\"))")
            self.emit(f"print(join(map(unicode.codes({s}), x => str(x)), \",\"))")
            self.emit(f"print(unicode.width({s}))")
        elif c == 6:
            self.uses.add("url")
            src = self.pick(URLS) if self.chance(0.7) else s
            self.emit(f"if let u = url.parse({src}) {{")
            self.emit("\tprint(u.scheme + \" \" + u.host + \" \" + str(u.port) + \" \" + u.path + \" \" + u.query + \" \" + u.fragment)")
            self.emit("\tprint(url.build(u))")
            self.emit(f"\tprint(url.resolve(url.build(u), {q(self.pick(['../x', '?q=1', '#f', '/abs', 'rel/a', '//h/p']))}) ?? \"bad\")")
            self.emit("} else e {")
            self.emit("\tprint(e)")
            self.emit("}")
            self.emit(f"print(url.decode({s}) ?? \"bad\")")
            self.emit(f"if let m = url.parse_query({s}) {{")
            self.emit("\tprint(url.encode_query(m))")
            self.emit("}")
        elif c == 7:
            self.uses.add("html")
            tpl = self.pick(["<p>{{a}}</p>", "{{#a}}yes {{a}}{{/a}}{{^a}}no{{/a}}", "{{{a}}}|{{ a }}", "{{b}}", "{{#a}}x"])
            self.emit(f"print(html.render({q(tpl)}, {{\"a\": {s}}}) ?? \"bad template\")")
        elif c == 8:
            self.uses.add("collections")
            n = self.name("c")
            ar = self.flush(lambda: self.expr(arr(INT), 1))
            kind = self.pick(["heap", "set", "deque", "counter", "sorted"])
            if kind == "heap":
                self.emit(f"let {n} = collections.heap_of({ar})")
                self.emit(f"while len({n}) > 0 {{")
                self.emit(f"\tprint(pop({n}) ?? -1)")
                self.emit("}")
            elif kind == "set":
                self.emit(f"let {n} = collections.set_of({ar})")
                self.emit(f"add({n}, {self.flush(lambda: self.expr(INT, 2))})")
                self.emit(f"let {n}s = items({n})")
                self.emit(f"sort({n}s)")
                self.emit(f"print(join(map({n}s, x => str(x)), \",\"))")
            elif kind == "deque":
                self.emit(f"let {n} = collections.deque_of({ar})")
                self.emit(f"push_front({n}, {self.flush(lambda: self.expr(INT, 2))})")
                self.emit(f"print(pop_back({n}) ?? -1)")
                self.emit(f"print(front({n}) ?? -1)")
                self.emit(f"for x in {n} {{")
                self.emit("\tprint(x)")
                self.emit("}")
            elif kind == "counter":
                self.emit(f"let {n} = collections.counter_of({ar})")
                self.emit(f"print(total({n}))")
                self.emit(f"print(get({n}, {self.flush(lambda: self.expr(INT, 2))}))")
            else:
                self.emit(f"let {n} = collections.sorted_map[int, str]()")
                self.emit(f"for x in {ar} {{")
                self.emit(f"\tset({n}, x, str(x * 2))")
                self.emit("}")
                self.emit(f"for k in keys({n}) {{")
                self.emit(f"\tprint(str(k) + \"=\" + (get({n}, k) ?? \"\"))")
                self.emit("}")
                self.emit(f"print(floor({n}, {self.r.randint(-3, 10)}) ?? -99)")
        elif c >= 10:
            k = self.r.randint(0, 3)
            if k == 0:
                self.uses.add("time")
                t = self.flush(lambda: self.expr(LONG, 2))
                fmt = q(self.pick(["%Y-%m-%d %H:%M:%S", "%a %b %j %%", "%f %z", "%Y"]))
                self.emit(f"print(time.format(({t}) % long(253402300799000), {fmt}))")
                self.emit(f"print(time.duration(({t}) % long(100000000000)))")
                self.emit(f"print(time.parse({q(self.pick(['2024-02-29 12:00:00', '1970-01-01 00:00:00', '2023-02-29 00:00:00', 'x']))}, \"%Y-%m-%d %H:%M:%S\") ?? long(-1))")
                self.emit(f"print(time.make({self.r.randint(1, 9999)}, {self.r.randint(1, 12)}, {self.r.randint(1, 28)}, {self.r.randint(0, 23)}, 0, 0))")
            elif k == 1:
                self.uses.add("zip")
                n = self.name("z")
                self.emit(f"if let {n} = zip.compress({s}) {{")
                self.emit(f"\tprint((zip.decompress({n}) ?? \"bad\") == {s})")
                self.emit("}")
                self.emit(f"print(zip.decompress({s}) ?? \"not gzip\")")
            elif k == 2:
                self.uses.add("config")
                self.uses.add("json")
                src = q(self.pick(['a = 1\\n[b]\\nc = \\"x\\"', 'x = [1, 2]\\ny = 0x1F', 'bad =', 'k = 1e3\\nk2 = true'])) if self.chance(0.7) else s
                self.emit(f"if let v = config.parse_toml({src}) {{")
                self.emit("\tprint(json.write(v))")
                self.emit("} else e {")
                self.emit("\tprint(e)")
                self.emit("}")
            else:
                self.uses.add("vector")
                a = self.flush(lambda: self.expr(F32, 2))
                mv, pv, qv, rv = (self.name(x) for x in ("mv", "pv", "qv", "rv"))
                self.emit(f"let {mv} = vector.translation(vec3({a}, 1.0, -2.0)) * vector.scaling(vec3(2.0))")
                self.emit(f"let {pv} = vector.transform_point({mv}, vec3(1.0, {a}, 0.5))")
                self.emit(f"print($\"{{{pv}.x}} {{{pv}.y}} {{{pv}.z}}\")")
                self.emit(f"let {qv} = vector.quat_axis_angle(normalize(vec3(0.0, 1.0, {a})), {a})")
                self.emit(f"let {rv} = vector.rotate({qv}, vec3(1.0, 0.0, 0.0))")
                self.emit(f"print($\"{{{rv}.x}} {{{rv}.y}} {{{rv}.z}} {{length({rv})}}\")")
        else:
            self.uses.add("random")
            self.emit(f"random.seed(long({self.r.randint(0, 1000)}))")
            n = self.name("rr")
            ar = self.flush(lambda: self.expr(arr(INT), 1))
            self.emit(f"let {n} = {ar}")
            self.emit(f"random.shuffle({n})")
            self.emit(f"print(join(map({n}, x => str(x)), \",\"))")
            self.emit(f"print(random.int({self.r.randint(-5, 0)}, {self.r.randint(0, 100)}))")
            self.emit("print(random.f64())")
            self.emit("print(random.bits())")

    # ---- program
    def make(self):
        self.scopes = [[]]
        self.extra = []  # structs and globals that statements asked for
        nst = self.r.randint(1, 3)
        for k in range(nst):
            s = f"S{k}"
            fs = []
            # a struct of numbers and value structs that no statement changes is a value struct (spec/values.md)
            value = k == 0 or ("S0" not in self.mutable and self.chance(0.4))
            for j in range(self.r.randint(1, 4)):
                if k == 0:
                    ft = self.pick([INT, F64, BOOL, LONG, F32])
                elif value:
                    ft = self.pick([INT, F64, BOOL, F32, ("struct", "S0"), ("struct", f"S{k - 1}")])
                else:
                    ft = self.pick([INT, F64, STR, BOOL, arr(INT), arr(STR), LONG, ("struct", "S0")])
                fs.append((f"f{j}", ft))
            self.structs[s] = fs
            if not value or (k == 0 and self.chance(0.3)) or any(t[1] in self.mutable for _, t in fs if isinstance(t, tuple)):
                self.mutable.add(s)
        for k in range(self.r.randint(1, 2)):
            vs = []
            for j in range(self.r.randint(1, 4)):
                ts = [self.pick([INT, STR, F64, BOOL, ("struct", "S0")]) for _ in range(self.r.randint(0, 2))]
                vs.append((f"V{k}x{j}", ts))
            self.enums[f"E{k}"] = vs
        self.kinds["K0"] = [f"K0v{j}" for j in range(self.r.randint(1, 4))]
        self.consts = []
        for k in range(self.r.randint(0, 3)):
            t = self.pick([INT, INT, F64, STR, LONG])
            v = {INT: f"{self.r.randint(-50, 50)} * {self.r.randint(0, 9)} + {self.r.randint(0, 99)}", F64: f"{self.f64_lit()} * 2.0", STR: q(self.pick(STRS)) + " + " + q("c"), LONG: "4294967296 * 3"}[t]
            self.consts.append((f"C{k}", t, v))
        # function headers first
        nf = self.r.randint(1, 6)
        for k in range(nf):
            ps = [(f"q{k}x{j}", self.pick([INT, INT, STR, F64, LONG, arr(INT), arr(STR), ("struct", self.pick(list(self.structs))), BOOL]))
                  for j in range(self.r.randint(0, 3))]
            ret = self.pick([INT, STR, F64, LONG, BOOL, None, res(INT), res(STR), opt(INT), opt(STR), ("struct", self.pick(list(self.structs))), arr(INT)])
            self.funcs.append({"name": f"fn{k}", "params": ps, "ret": ret, "idx": k, "pure": all(isinstance(t, str) for _, t in ps)})
        body = []
        for f in self.funcs:
            text = self.function(f)
            # spawn runs only functions that print nothing (and call only such functions): output order stays fixed
            calls_impure = any(g["name"] + "(" in "\n".join(text[1:]) for g in self.funcs if not g["pure"] and g is not f)
            f["pure"] = f["pure"] and not any("print(" in l for l in text) and not calls_impure
            body += text
        # a bounded recursive function
        rec = ["fn rec(n: int, acc: long) -> long {", "\tif n <= 0 {", "\t\treturn acc", "\t}",
               f"\treturn rec(n - 1, acc * long({self.r.randint(1, 7)}) + long(n))", "}"]
        self.funcs.append({"name": "rec", "params": [("n", INT), ("acc", LONG)], "ret": LONG, "idx": nf, "pure": True})
        # main
        self.cur = None
        self.ret = "void"
        self.lines = []
        self.ind = 1
        self.scopes = [[{"n": n, "t": t, "mut": False} for n, t, _ in self.consts], []]
        for _ in range(self.r.randint(5, 25)):
            self.stmt(0)
        self.emit(f"print(rec({self.r.randint(0, 30)}, long(1)))")
        extra = ""
        if self.chance(0.3):
            lname = self.pick(["gpu", "lib", "shapes"])
            lsrc, lmain = lib_file(self.r, lname)
            self.uses.add(lname)
            for l in lmain:
                self.emit(l)
            extra = f"//// FILE {lname}.fdg\n" + lsrc
        for v in self.vars(lambda v: v["t"] in PRINTABLE and not v["n"].startswith("C")):
            self.emit(f"print({v['n']})")
        main = ["fn main() {"] + self.lines + ["}"]
        head = [f"use {m}" for m in sorted(self.uses)]
        types = []
        for s, fs in self.structs.items():
            types.append(f"struct {s} {{")
            types += ["\t" + g for g in self.grouped(fs)]
            types.append("}")
        for e, vs in self.enums.items():
            types.append(f"enum {e} {{ " + ", ".join(v + (f"({', '.join(tn(t) for t in ts)})" if ts else "") for v, ts in vs) + " }")
        for e, vs in self.kinds.items():
            types.append(f"enum {e} {{ " + ", ".join(vs) + " }")
        types += self.extra + GENERICS
        types += [f"const {n} = {v}" for n, _, v in self.consts]
        return "\n".join(head + types + body + rec + main) + "\n" + extra

    def grouped(self, fs):
        """Names with their types; neighbours of one type often share it: `a, b: int`."""
        out = []
        for n, t in fs:
            if out and out[-1][1] == t and self.chance(0.5):
                out[-1][0] += ", " + n
            else:
                out.append([n, t])
        return [f"{n}: {tn(t)}" for n, t in out]

    def function(self, f):
        self.cur = f["idx"]
        self.ret = f["ret"] if f["ret"] is not None else "void"
        self.lines = []
        self.ind = 1
        self.scopes = [[{"n": n, "t": t, "mut": False} for n, t, _ in self.consts], [{"n": n, "t": t, "mut": False} for n, t in f["params"]]]
        self.loops = 0
        for _ in range(self.r.randint(1, 8)):
            self.stmt(1)
        rt = f["ret"]
        if rt is not None:
            if isinstance(rt, tuple) and rt[0] == "res" and self.chance(0.6):
                self.emit(f"if {self.flush(lambda: self.expr(BOOL, 2))} {{")
                self.emit(f"\tfail({self.flush(lambda: self.expr(STR, 2))})")
                self.emit("}")
                # ? on another error function
                inner = self.callable(rt)
                if inner and self.chance(0.5):
                    g = self.pick(inner)
                    n = self.name("u")
                    self.emit(f"let {n} = {g['name']}({self.flush(lambda: self.args(g, 1))})?")
                    self.declare(n, rt[1], False)
            if isinstance(rt, tuple) and rt[0] == "opt" and self.chance(0.4):
                inner = self.callable(rt)
                if inner:
                    g = self.pick(inner)
                    n = self.name("u")
                    self.emit(f"let {n} = {g['name']}({self.flush(lambda: self.args(g, 1))})?")
                    self.declare(n, rt[1], False)
            if isinstance(rt, tuple) and rt[0] == "struct" and self.chance(0.6):
                # memory the call makes and frees on return, next to a struct it gives back (interpreters keep it
                # on the heap)
                n = self.name("own")
                self.emit(f"let {n} = array({self.r.randint(1, 5)}, {self.flush(lambda: self.expr(INT, 1))})")
                self.declare(n, arr(INT), False)
                self.declare(n + "[0]", INT, False)
            want = rt[1] if isinstance(rt, tuple) and rt[0] in ("res",) else rt
            self.emit(f"return {self.flush(lambda: self.expr(want, 0))}")
        head = ", ".join(self.grouped(f["params"]))
        ret = f" -> {tn(rt)}" if rt is not None else ""
        return [f"fn {f['name']}({head}){ret} {{"] + self.lines + ["}"]


GENERICS = """fn g_int(n: int) -> int { return n }
enum Bad { TooBig(int), Negative }
fn small(x: int) -> int!Bad {
	if x < 0 {
		fail(Negative)
	}
	if x > 1000 {
		fail(TooBig(x))
	}
	return x * 2
}
fn checked_all(xs: [int]) -> int! {
	var t = 0
	for x in xs {
		t += small(x)?
	}
	return t
}
fn produce(c: chan[int], n: int, k: int) {
	for i in 0..n {
		send(c, i * k)
	}
	close(c)
}
fn g_cut(s: str) -> str {
	if len(s) > 300 {
		return s[..300]
	}
	return s
}
fn g_at[T](a: [T], i: int, d: T) -> T {
	if len(a) == 0 {
		return d
	}
	return a[(i % len(a) + len(a)) % len(a)]
}
fn g_check[T](c: bool, x: T) -> T! {
	if c {
		fail("checked")
	}
	return x
}
struct Box[T] {
	item: T
}
fn g_box[T](x: T) -> Box[T] {
	return Box { item: x }
}
fn g_last[T](a: [T], d: T) -> T {
	if len(a) == 0 {
		return d
	}
	return a[len(a) - 1]
}
fn g_pick[T](c: bool, a: T, b: T) -> T {
	if c {
		return a
	}
	return b
}
// A shared fill evaluates the argument exactly once, including at length zero.
fn g_repeat[T](n: int, value: T) -> [T] {
	return map(array(n, 0), i => value)
}
fn g_first[T](a: [T]) -> T? {
	if len(a) == 0 {
		return none
	}
	return a[0]
}
fn g_top[T: ord](a: [T]) -> T {
	var m = a[0]
	for x in a {
		if x > m {
			m = x
		}
	}
	return m
}""".split("\n")

REGEXES = ["a+", "[0-9]+", "(.)(.)", "\\\\s+", "^", "$", "\\\\b", "(?i)A", "(?P<w>\\\\w+)", "a*?", "[^,]*", "x|y|", "(a|b)*c",
           "\\\\d{2,3}", "[[:alpha:]]+", "(?m)^.", ".", "é|日", "(?s).+", "\\\\B", "(a)?b"]
JSONS = ['"{\\"a\\": [1, 2.5, \\"x\\"], \\"b\\": null}"', '"[1, 2, 3]"', '"{\\"a\\": {\\"b\\": true}}"', '"\\"\\\\u00e9\\\\ud83d\\\\ude00\\""',
         '"1e999"', '"[1,]"', '"{\\"a\\":1,\\"a\\":2}"', '"-0"', '"[[[[]]]]"', '"{\\"a\\":[\\"\\\\n\\"]}"', '"12345678901234567890"', '"tru"', '""']
CSVS = ['"a,b\\n1,2\\n"', '"\\"x,y\\",z\\r\\n\\"q\\"\\"q\\",\\n"', '"a,\\"b\\nc\\",d"', '"\\"open"', '"a\\"b,c"', '",,\\n\\n,"', '""']
URLS = ['"https://Example.com:8080/a%20b/c?q=fledge+lang&page=2#top"', '"http://u:p@[::1]:80/x"', '"mailto:a@b.c"', '"ftp://h/%zz"',
        '"https://h:99999/"', '"a:b"', '"HTTP://H.COM/./a/../b?#"', '"https://h/p?a=1&a=2&b"']


def main():
    seed = int(sys.argv[1])
    print(Gen(seed, "--no-modules" not in sys.argv).make(), end="")


if __name__ == "__main__":
    main()
