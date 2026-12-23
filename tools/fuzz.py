#!/usr/bin/env python3
"""Differential fuzzer: random valid, terminating programs, run by both backends.

  tools/fuzz.py --seed 1 --count 300 [--fledge PATH] [--dir DIR] [--jobs 2] [--aot] [--interpret] [--no-release] [--max-seconds N]
  tools/fuzz.py --seed 1 --show 17        print program 17 and stop

Program N of seed S depends only on S and N. Compares stdout, exit code and the
runtime error JSON of `fledge run` and `fledge build --release` (with --aot also
`fledge build`). Programs that differ stay in --dir. Exit code 1 on any difference.
"""
import argparse, os, random, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

INT, LONG, U64, I128, U128, FLOAT, F32, BOOL, STR = "int", "long", "u64", "i128", "u128", "f64", "f32", "bool", "str"
WHOLE = [INT, LONG, U64]
WIDE = [I128, U128]  # not for keys, patterns and ranges
NUMBERS = WHOLE + WIDE + [FLOAT, F32]
FLOATY = [FLOAT, F32]
SCALARS = NUMBERS + [BOOL, STR]
# only for stored data -> type of a value that is read, and how to make an int fit
SMALL = {"u8": INT, "i8": INT, "u16": INT, "i16": INT, "u32": LONG}
FIT = {"u8": "({}) & 255", "i8": "(({}) & 255) - 128", "u16": "({}) & 65535", "i16": "({}) % 32768", "u32": "({}) & 4294967295"}
INTS = [0, 1, 2, 3, 5, 7, 10, 31, 32, 63, 255, 256, 1000003, 65535, 2**30, 2**31 - 1, 2**31 - 2, -1, -2, -7, -8, -128, -32768, -2**31, -2**31 + 1]
LONGS = INTS + [64, 2**31, 2**32, 2**53, 2**53 + 1, 2**63 - 1, 2**63 - 2, -2**31 - 1, -2**63 + 1]
U64S = [x for x in LONGS if x >= 0] + [2**63, 2**64 - 1, 2**64 - 2]
I128S = LONGS + U64S + [2**64, 10**30, 2**127 - 1, -2**127, -2**127 + 1, -2**64]
U128S = U64S + [2**64, 10**30, 2**127, 2**128 - 1, 2**128 - 2]
FLOATS = ["0.0", "1.0", "0.1", "0.5", "2.5", "3.0", "1e9", "1e15", "1e16", "1e300", "1e-300", "5e-324",
          "123456.789", "9.2233720368547758e18", "-0.0", "-1.0", "-1.5", "-2.0", "-1e19", "0.3333333333333333"]
# literals of f32: none too large for it, and as many digits as it keeps
FLOATS32 = ["0.0", "1.0", "0.1", "0.5", "2.5", "3.0", "1e9", "1e15", "3e38", "1e-30", "1e-45", "123456.79",
            "16777216.0", "-0.0", "-1.0", "-1.5", "-1e19", "0.33333334"]
STRS = ['""', '"a"', '"b"', '"abc"', '"fledge"', r'"q\"\\"', r'"l\n\t."', '"héé"', r'"z\0z"']
BUDGET = 3000  # statements one function may run


def val(t):
    """The type of an expression that reads a stored t."""
    return SMALL.get(t, t)


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.out, self.ind, self.n = [], 0, 0
        self.in_index = False
        self.inner = 0     # inline functions around the current expression
        self.structs = {}  # name -> [(field, type)]
        self.enums = {}    # name -> [(variant, [type])]; the first variant has only scalar values
        self.looping = False
        self.funcs = []    # (name, params, ret, cost)

    def pick(self, xs):
        return xs[self.r.randrange(len(xs))]

    def chance(self, p):
        return self.r.random() < p

    def line(self, s):
        self.out.append("    " * self.ind + s)

    def name(self, p):
        self.n += 1
        if f"{p}{self.n}" in ("f32", "f64", "u8", "i8", "u16", "i16", "u32", "u64"):  # names of types
            self.n += 1
        return f"{p}{self.n}"

    # ---- types ----
    def type(self, depth=2):
        x = self.r.random()
        if x < 0.3 and depth:
            return "[" + self.item(depth - 1) + "]"
        if x < 0.45 and (self.structs or self.enums):
            return self.pick(list(self.structs) + 2 * list(self.enums))
        if x < 0.53 and depth:
            return "{" + self.pick([INT, STR, LONG, U64] + self.plain()) + ": " + self.pick(SCALARS + list(SMALL) + ["[int]", "[u8]"] + self.plain()) + "}"
        return self.pick([INT, INT, INT, INT, LONG, LONG, U64, self.pick(WIDE), FLOAT, F32, BOOL, STR])

    def item(self, depth):
        """The type of an array item, a field, or a value of an enum."""
        return self.pick(list(SMALL)) if self.chance(0.35) else self.type(depth)

    def put(self, t, d):
        """A value to store as a t."""
        if t not in SMALL:
            return self.expr(t, d)
        e = self.expr(val(t) if t != "u8" or self.chance(0.8) else LONG, d)
        return f"{val(t)}({e})" if self.chance(0.02) else FIT[t].format(e)

    def plain(self):
        """Enums without any values, which can do more than others."""
        return [n for n, vs in self.enums.items() if not any(ts for _, ts in vs)]

    def variant(self, t, v):
        return f"{t}.{v}" if v == "Nil" or self.chance(0.2) else v

    # ---- expressions ----
    def visible(self):
        return {n: v for s in self.scopes for n, v in s.items()}  # inner names win

    def vars(self, t, mutable=False):
        return [n for n, (ty, m) in self.visible().items() if ty == t and (m or not mutable)]

    def all_vars(self):
        return [(n, ty) for n, (ty, _) in self.visible().items()]

    def index(self, d):
        """An index that is normally inside an array of 4 or more items."""
        x = self.r.random()
        if self.in_index or x < 0.5:
            return str(self.r.randrange(4))
        self.in_index = True  # an index inside an index is a literal, so this ends
        e = self.expr(INT, d)
        self.in_index = False
        return f"at({e})" if x < 0.51 else f"({self.expr(LONG, 0) if x > 0.9 else e}) & 3"

    def call(self, t, d):
        fs = [f for f in self.funcs if f[2] == t and f[3] * self.mult <= BUDGET - self.cost]
        if not fs:
            return None
        f = self.pick(fs)
        self.cost += f[3] * self.mult
        return f"{f[0]}({', '.join(self.expr(p, d) for p in f[1])})"

    def some(self, start):
        """A variable whose type begins with `start` and its type, or a literal."""
        vs = [(n, t) for n, t in self.all_vars() if t[0] == start]
        if vs:
            return self.pick(vs)
        return ("[4, 1, 3, 2]", "[int]") if start == "[" else ("{7: 1, 5: 2}", "{int: int}")

    def fun(self, ps, ret, d):
        """A function argument: inline, or the name of a function that fits."""
        old = self.mult
        self.mult *= 8
        fs = [f for f in self.funcs if f[1] == [val(p) for p in ps] and f[2] == ret and f[3] * self.mult <= BUDGET - self.cost]
        if fs and self.chance(0.4):
            f = self.pick(fs)
            self.cost += f[3] * self.mult
            self.mult = old
            return f[0]
        names = [self.name("x") if self.chance(0.8) or not self.visible() else self.pick(list(self.visible())) for _ in ps]
        if len(set(names)) < len(names):
            names = [self.name("x") for _ in ps]
        self.inner += 1
        self.scopes.append({n: (val(t), False) for n, t in zip(names, ps)})
        e = self.wrap(ret, self.put(ret, d if self.inner < 3 else 0))
        self.scopes.pop()
        self.inner -= 1
        self.mult = old
        return (names[0] if len(ps) == 1 else f"({', '.join(names)})") + " => " + e

    def word(self, t, d):
        """A call of an array, map or text built-in that gives t, or None."""
        e = lambda ty: self.expr(ty, d - 1)
        a, at = self.some("[")
        el = at[1:-1]
        m, mt = self.some("{")
        k, v = mt[1:-1].split(": ", 1)
        c = []
        plain = self.plain()
        if val(v) == t:
            c += [lambda: f"get({m}, {e(k)}, {e(t)})"] * 2
            if self.chance(0.05):
                c.append(lambda: f"{m}[{e(k)}]")
        if t in NUMBERS:
            c += [lambda: f"{self.pick(['min', 'max'])}({e(t)}, {e(t)})"]
            if t not in (U64, U128):
                c.append(lambda: f"abs({e(t)})")
            if t != INT:
                c += [lambda: f"sum({a}, {self.fun([el], self.pick([INT, t]) if t == LONG else t, d - 1)})"]
                c.append(lambda: f"sum(map({a}, {self.fun([el], self.pick([INT, t]) if t == LONG else t, d - 1)}))")
            if val(el) == t or t == LONG and val(el) == INT:
                c += [lambda: f"sum({a})"] * (t != INT)
            if val(el) == t:
                c += [lambda: f"{self.pick(['min', 'max'])}({a})"]
        if t == INT:
            c += [lambda: f"len({m})", lambda: f"find({e(STR)}, {e(STR)})", lambda: f"count({a}, {self.fun([el], BOOL, d - 1)})",
                  lambda: f"len(filter({a}, {self.fun([el], BOOL, d - 1)}))"]
        if t == BOOL:
            c += [lambda: f"has({m}, {e(k)})", lambda: f"{self.pick(['contains', 'starts_with', 'ends_with'])}({e(STR)}, {e(STR)})"]
            c += [lambda: f"{self.pick(['any', 'all'])}({a}, {self.fun([el], BOOL, d - 1)})"] * 3
            if val(el) in SCALARS + plain:
                c += [lambda: f"contains({a}, {e(val(el))})"] * 2
        if t == STR:
            c += [lambda: f"{self.pick(['trim', 'upper', 'lower'])}({e(STR)})", lambda: f"cut(replace({e(STR)}, {self.pick(STRS[1:])}, cut({e(STR)})))",
                  lambda: f"cut(join(map({a}, {self.fun([el], STR, d - 1)}), {self.pick(STRS)}))"]
        if t[0] == "[":
            u = t[1:-1]
            c += [lambda: f"map({a}, {self.fun([el], u, d - 1)})"] * 4
            if el == u:
                c += [lambda: f"filter({a}, {self.fun([el], BOOL, d - 1)})"] * 3 + [lambda: f"copy({a})"]
                if val(u) in WHOLE + [STR] + plain:
                    c.append(lambda: f"unique({a})")
            if k == u:
                c.append(lambda: f"keys({m})")
            if u == INT:
                c.append(lambda: f"range({self.r.randrange(-2, 3)}, {e(INT)} & 7)")
            if u == STR:
                c.append(lambda: f"split(cut({e(STR)}), {self.pick(STRS[1:])})")
        if t == mt:
            c.append(lambda: f"copy({m})")
        return self.pick(c)() if c else None

    def path(self, t):
        """A read through an array item or a field of type t, or None."""
        c = []
        for n, ty in self.all_vars():
            if ty[0] == "[" and val(ty[1:-1]) == t:
                c.append((ty[1:-1], lambda n=n: f"{n}[{self.index(1)}]"))
            if ty[:2] == "[[" and val(ty[2:-2]) == t:
                c.append((ty[2:-2], lambda n=n: f"{n}[{self.index(1)}][{self.index(1)}]"))
            for f, ft in self.structs.get(ty, []):
                if val(ft) == t:
                    c.append((ft, lambda n=n, f=f: f"{n}.{f}"))
                if ft[0] == "[" and val(ft[1:-1]) == t:
                    c.append((ft[1:-1], lambda n=n, f=f: f"{n}.{f}[{self.index(1)}]"))
        if not c:
            return None
        kept, p = self.pick(c)
        p = p()
        self.kept = kept  # how the last path is stored
        return p

    def leaf(self, t):
        x = self.r.random()
        if x < 0.5 and self.vars(t):
            return self.pick(self.vars(t))
        if x < 0.75:
            p = self.path(t)
            if p:
                return p
        if t == INT:
            return str(self.pick(INTS) if self.chance(0.2) else self.r.randrange(-9, 20))
        if t == LONG:
            return f"long({self.pick(LONGS) if self.chance(0.5) else self.r.randrange(-9, 20)})"
        if t == I128:
            return f"i128({self.pick(I128S) if self.chance(0.5) else self.r.randrange(-9, 20)})"
        if t in (U64, U128):
            n = self.pick(U64S if t == U64 else U128S) if self.chance(0.5) else self.r.randrange(20)
            return f"{t}({n if self.chance(0.5) else hex(n)})"
        if t == FLOAT:
            return self.pick(FLOATS)
        if t == F32:
            # as f32(x): a bare literal is an f64 where no f32 is expected, e.g. in sum(a, x => 0.5) < y
            return f"f32({self.pick(FLOATS32)})"
        if t == BOOL:
            return self.pick(["true", "false"])
        if t == STR:
            return self.pick(STRS)
        if self.vars(t):
            return self.pick(self.vars(t))
        return self.fresh(t, 0)

    def fresh(self, t, d):
        if t[0] == "[":
            el = t[1:-1]
            if self.chance(0.3):
                return self.repeat(el, d)
            return "[" + ", ".join(self.put(el, d) for _ in range(self.r.randrange(4, 6))) + "]"
        if t[0] == "{":
            k, v = t[1:-1].split(": ", 1)
            return "{" + ", ".join(f"{self.expr(k, d)}: {self.put(v, d)}" for _ in range(self.r.randrange(1, 5))) + "}"
        if t in self.enums:
            v, ts = self.pick(self.enums[t]) if d > 0 else self.enums[t][0]
            return self.variant(t, v) + (f"({', '.join(self.put(a, d - 1) for a in ts)})" if ts else "")
        fs = list(self.structs[t])
        self.r.shuffle(fs)  # values are evaluated in the written order
        return t + " { " + ", ".join(f"{f}: {self.put(ft, d)}" for f, ft in fs) + " }"

    def repeat(self, el, d):
        """An array of one value written once. `array(n, x)` is refused when all places would share x (FDG0032)."""
        n = self.r.randrange(4, 7)
        if val(el) in SCALARS + self.plain():
            return f"array({n}, {self.put(el, d)})"
        old = self.mult
        self.mult *= n  # from here on the value is made for each place
        x = self.r.random()
        if x < 0.3 and el[0] in "[{" and self.vars(el):
            e = f"array({n}, copy({self.pick(self.vars(el))}))"
        elif x < 0.6 and el[0] == "[" and val(el[1:-1]) in SCALARS:
            e = f"array({n}, [{', '.join(self.put(el[1:-1], d) for _ in range(self.r.randrange(4, 6)))}])"
        else:
            e = f"map(range(0, {n}), {self.name('x')} => {self.put(el, d)})"
        self.mult = old
        return e

    def expr(self, t, d):
        if d <= 0 or self.chance(0.12):
            return self.leaf(t)
        if self.chance(0.22):
            c = self.call(t, d - 1)
            if c:
                return c
        if t in (BOOL, STR) and self.plain() and self.chance(0.12):
            p = self.pick(self.plain())
            a = self.expr(p, d - 1)
            if t == STR:
                return f"str({a})"
            return f"({a} {self.pick(['==', '!='])} {self.expr(p, d - 1)})"
        if self.chance(0.25 if t in SCALARS else 0.6):
            c = self.word(t, d)
            if c:
                return c
        e = lambda ty: self.expr(ty, d - 1)
        if t in [LONG, U64] + WIDE:
            k = self.r.randrange(12)
            # the other side may be an int for a long; a number needs no type next to one
            side = lambda: str(self.r.randrange(20)) if self.chance(0.2) else e(self.pick({LONG: [INT], I128: WHOLE, U128: [U64]}[t])) if t != U64 and self.chance(0.3) else e(t)
            if k < 6:
                op = self.pick("+ - * + - * & | ^ << >>".split())
                l, r = (e(t), e(self.pick([INT, LONG, t]))) if op in ("<<", ">>") else (side(), e(t)) if self.chance(0.4) else (e(t), side())
                return f"({l} {op} {r})"
            if k == 6:
                r = e(t) if self.chance(0.12) else f"({e(t)} | 1)"
                return f"({e(t)} {self.pick('/%')} {r})"
            if k == 7:
                return self.pick(["-{}", "~{}"]).format(f"({e(t)})")
            if k < 11:
                # an int expression in here is computed as a long
                return f"{t}({e(self.pick([INT, INT, INT, LONG, U64] + (WIDE if t in WIDE or self.chance(0.1) and t == U64 else [FLOAT])))})"
            return self.leaf(t)
        if t == INT:
            k = self.r.randrange(14)
            if k < 5:
                op = self.pick("+ - * + - * & | ^ << >>".split())
                l, r = e(INT), e(INT)
                if op in "+-*" and self.chance(0.95):  # most would overflow
                    l, r = (f"({l}) % 30000", f"({r}) % 30000") if op == "*" else (f"({l}) / 2", f"({r}) / 2")
                return f"({l} {op} {r})"
            if k == 5:
                r = e(INT) if self.chance(0.12) else f"({e(INT)} | 1)"
                return f"({e(INT)} {self.pick('/%')} {r})"
            if k == 6:
                return self.pick(["-{}", "- -{}", "~{}"]).format(f"({e(INT)})")
            if k == 13:
                x = self.pick([LONG, U64] + WIDE)
                return f"int({e(x)})" if self.chance(0.05) else f"int({e(x)} {self.pick(['& 2147483647', '% 1000003'])})"
            if k == 7:
                return f"int({e(self.pick([FLOAT, F32, INT]))})"
            if k == 8:
                vs = [n for n, ty in self.all_vars() if ty[0] in "[{" or ty == STR]
                return f"len({self.pick(vs) if vs else e(STR)})"
            if k == 9:
                s = e(STR)
                return f"({s} + \"wxyz\")[{self.index(d - 1)}]"
            if k == 10 and self.vars("[int]"):
                v = self.pick(self.vars("[int]"))
                return self.pick([f"tick({v})", f"tick({v})", f"pop({v})" if self.chance(0.15) else f"tick({v})"])
            return self.leaf(t)
        if t in FLOATY:
            k = self.r.randrange(9)
            if k < 5:
                return f"({e(t)} {self.pick('+-*/')} {e(t)})"
            if k == 5:
                return f"-({e(t)})"
            if k == 6:
                return f"{self.pick(['sqrt', 'floor'])}({e(t)})"
            if k == 7:
                return f"{t}({e(self.pick([INT, INT, LONG, F32] + ([FLOAT] if t == FLOAT else [])))})"
            return self.leaf(t)
        if t == BOOL:
            k = self.r.randrange(9)
            if k < 3:
                return f"({e(INT)} {self.pick('== != < <= > >='.split())} {e(INT)})"
            if k == 3:
                ty = self.pick(FLOATY)
                return f"({e(ty)} {self.pick('== != < <= > >='.split())} {e(ty)})"
            if k == 4:
                ty = self.pick([STR, BOOL])
                return f"({e(ty)} {self.pick(['==', '!='])} {e(ty)})"
            if k < 7:
                return f"({e(BOOL)} {self.pick(['&&', '||'])} {e(BOOL)})"
            if k == 7:
                return f"!{e(BOOL)}" if self.chance(0.5) else f"!({e(BOOL)})"
            return self.leaf(t)
        if t == STR:
            k = self.r.randrange(7)
            if k < 2:
                return f"({e(STR)} + {e(STR)})"
            if k < 4:
                return f"str({e(self.pick(SCALARS))})"
            if k == 4:
                if self.chance(0.06):
                    return f"slice({e(STR)}, at({self.r.randrange(-1, 3)}), at({self.r.randrange(-1, 6)}))"
                return f"slice({e(STR)} + \"....\", {self.r.randrange(3)}, {self.r.randrange(2, 5)})"
            if k == 5:
                return f"chr({e(INT)}" + ("" if self.chance(0.06) else " & 255") + ")"
            return self.leaf(t)
        return self.fresh(t, d - 1)

    # ---- statements ----
    def declare(self, n, t, mutable):
        self.scopes[-1][n] = (t, mutable)

    def wrap(self, t, e):
        return f"cut({e})" if t == STR else e  # keeps strings from doubling in a loop

    def block(self, n):
        self.ind += 1
        self.scopes.append({})
        for _ in range(n):
            self.stmt()
        self.scopes.pop()
        self.ind -= 1

    def let(self):
        t = self.type()
        v = self.name("v")
        if self.chance(0.1):  # shadow a name of an outer block
            names = [n for s in self.scopes[:-1] for n in s if n not in self.scopes[-1] and n not in self.keep]
            v = self.pick(names) if names else v
        e = self.expr(t, 3)
        m = self.chance(0.65)
        ann = f": {t}" if self.chance(0.3) or any(s in t for s in [*SMALL, F32]) else ""
        self.line(f"{'var' if m else 'let'} {v}{ann} = {self.wrap(t, e)}")
        self.declare(v, t, m)

    def assign(self):
        t = self.type(1)
        vs = [v for v in self.vars(t, True) if v not in self.keep]
        self.kept = t
        p = self.pick(vs) if vs and self.chance(0.6) else self.path(t)
        kept = self.kept
        if not p:
            return self.let()
        if t in WHOLE + WIDE and self.chance(0.5):
            op = self.pick("+ - * / % & | ^ << >>".split())
            # most sums of an int or smaller type would not fit
            if (t == INT or kept != t) and op not in "&/%>>" and self.chance(0.95):
                op = self.pick("&/%")
            r = self.expr(INT if t == LONG and self.chance(0.3) else t, 2)
            if op in "/%" and self.chance(0.95):
                r = f"({r}) | 1"
                if kept != t or t == INT:
                    r = f"({r}) & 1023"
            elif kept != t and op == "&":
                r = f"({r}) & 127"
            self.line(f"{p} {op}= {r}")
        elif t in FLOATY and self.chance(0.5):
            self.line(f"{p} {self.pick('+-*/')}= {self.expr(t, 2)}")
        elif t == STR and self.chance(0.2) and self.mult == 1:
            self.line(f"{p} += {self.expr(t, 1)}")
        else:
            self.line(f"{p} = {self.wrap(t, self.put(kept, 3))}")

    def arms(self, deep, value=None):
        """The rest of a match: the matched value and all arms. With `value`, the type that each arm gives."""
        x = self.r.random()
        left = None
        if self.enums and x < 0.65:
            t = self.pick(list(self.enums))
            names = [self.variant(t, v) for v, _ in self.enums[t]]
            left = len(names)
        elif x < 0.9:
            t = self.pick([INT, INT, LONG, U64])
            names = [str(k) for k in (range(8) if self.chance(0.7) else dict.fromkeys({INT: INTS, LONG: LONGS + [-2**63], U64: U64S}[t] + [7, 8, 9]))]
        elif x < 0.95:
            t, names, left = BOOL, ["true", "false"], 2
        else:
            t, names = STR, STRS
        e = self.expr(t, 2)
        if t in WHOLE and len(names) == 8 and self.chance(0.8):
            e = f"({e}) & {self.pick([3, 7, 15])}"
        order = list(range(len(names)))
        self.r.shuffle(order)
        stop = 0 if left and self.chance(0.6) else self.r.randrange(len(names))
        e = f"({e})" if "{" in e else e
        self.ind += 1
        lines = []
        n = 0
        while len(order) > stop or (order and left is None and n == 0):
            ks = [order.pop() for _ in range(min(len(order) - stop, self.pick([1, 1, 2, 3])))] or [order.pop()]
            n += 1
            ts = [self.enums[t][k][1] for k in ks] if t in self.enums else [[] for _ in ks]
            scope = {}
            pats = []
            for k, a in zip(ks, ts):
                vs = [self.name("x") if len(ks) == 1 and self.chance(0.8) else "_" for _ in a]
                scope.update({v: (val(ty), False) for v, ty in zip(vs, a) if v != "_"})
                pats.append(names[k] + (f"({', '.join(vs)})" if a else ""))
            lines.append((" | ".join(pats), scope))
        if order or left is None:
            lines.append(("_", {}))
        out, self.out = self.out, []
        for p, scope in lines:
            self.scopes.append(scope)
            if value and not (self.chance(0.15) and (self.looping or self.ret is not False)):
                self.line(f"{p} => {self.wrap(value, self.expr(value, 2))}")
            elif self.chance(0.4) and not value:
                old, self.out = self.out, []
                self.scopes.append({})
                self.assign()
                self.scopes.pop()
                new, self.out = self.out, old
                if len(new) == 1 and not new[0].strip().startswith("let") and not new[0].strip().startswith("var"):
                    self.line(f"{p} => {new[0].strip()}")
                else:
                    self.line(f"{p} => {{")
                    self.out += new
                    self.line("}")
            else:
                self.line(f"{p} => {{")
                self.ind += 1
                self.scopes.append({})
                for _ in range(self.r.randrange(0, 2 if deep else 4)):
                    self.stmt()
                jump = ["break", "continue"] if self.looping and self.chance(0.7) else []
                if value or jump and self.chance(0.4):
                    self.line(self.pick(jump or ["return" + (f" {self.wrap(self.ret, self.leaf(self.ret))}" if self.ret else "")]))
                self.scopes.pop()
                self.ind -= 1
                self.line("}")
            self.scopes.pop()
        self.ind -= 1
        new, self.out = self.out, out
        return e, new

    def match(self, deep):
        x = self.r.random()
        if x < 0.5:
            e, arms = self.arms(deep)
            self.line(f"match {e} {{")
        else:
            t = self.type(1)
            e, arms = self.arms(deep, t)
            if all(a.endswith("=> {") for a in arms if a.startswith("    " * (self.ind + 1)) and a[4 * self.ind + 4] not in " }"):
                return  # no arm gives a value
            vs = [v for v in self.vars(t, True) if v not in self.keep]
            p = self.path(t) if self.chance(0.5) else None
            p = p if p and self.kept == t else None
            if x < 0.58 and t == self.ret and len(self.scopes) > 2:
                self.line(f"return match {e} {{")
            elif p or vs:
                p = p or self.pick(vs)
                op = self.pick(["", "+", "-", "*"]) if t in [LONG, U64] + FLOATY + WIDE else ""
                self.line(f"{p} {op}= match {e} {{")
            else:
                v = self.name("v")
                self.line(f"{self.pick(['let', 'var'])} {v}: {t} = match {e} {{")
                self.declare(v, t, False)
        self.out += arms
        self.line("}")

    def stmt(self):
        self.cost += self.mult
        deep = len(self.scopes) > 5 or self.cost > BUDGET // 2
        if self.chance(0.12 if deep else 0.2):
            return self.match(deep)
        k = self.r.randrange(29)
        if k < 5 or (deep and 12 <= k < 18):
            self.let()
        elif k < 10:
            self.assign()
        elif k < 12:
            self.line(f"print({self.expr(self.pick(SCALARS), 3)})")
        elif k < 14:
            self.line(f"if {self.expr(BOOL, 3)} {{")
            self.block(self.r.randrange(0, 4))
            while self.chance(0.3):
                self.line(f"}} else if {self.expr(BOOL, 2)} {{")
                self.block(self.r.randrange(0, 3))
            if self.chance(0.5):
                self.line("} else {")
                self.block(self.r.randrange(0, 3))
            self.line("}")
        elif k < 16:
            self.for_loop()
        elif k < 18:
            w = self.name("w")
            n = self.r.randrange(1, 7)
            self.line(f"var {w} = {n}")
            self.declare(w, INT, False)
            self.keep.add(w)
            self.line(f"while {w} > 0" + (f" && {self.expr(BOOL, 2)}" if self.chance(0.4) else "") + " {")
            self.ind += 1
            self.line(f"{w} -= 1")
            self.ind -= 1
            self.loop_body(n)
            self.line("}")
        elif k == 18:
            vs = [(n, t) for n, t in self.all_vars() if t[0] == "["]
            if vs:
                n, t = self.pick(vs)
                if self.chance(0.7):  # the limit ends loops over the array
                    self.line(f"if len({n}) < 24 {{")
                    self.line(f"    push({n}, {self.wrap(t[1:-1], self.put(t[1:-1], 2))})")
                    self.line("}")
                elif self.chance(0.05):
                    self.line(f"pop({n})")
                else:
                    self.line(f"if len({n}) > 4 {{")
                    self.line(f"    pop({n})")
                    self.line("}")
        elif k == 19:
            fs = [t for t in {f[2] for f in self.funcs} if t]
            c = self.call(self.pick(sorted(fs) + [None]), 2) if fs else None
            if c:
                self.line(c)
        elif k == 20:
            t = self.pick(SCALARS)
            e = self.expr(t, 2)
            if self.chance(0.06):
                self.line(f"assert {e} {'==' if t in (STR, BOOL) else '<='} {self.expr(t, 2)}")
            elif t not in FLOATY:
                v = self.name("v")
                self.line(f"let {v} = {self.wrap(t, e)}")
                self.declare(v, t, False)
                self.line(f"assert {v} == {v}")
        elif k == 21:
            n, t = self.some("{")
            k, v = t[1:-1].split(": ", 1)
            if n[0] != "{":
                x = self.r.random()
                if x < 0.6:
                    self.line(f"{n}[{self.wrap(k, self.expr(k, 2))}] = {self.wrap(v, self.put(v, 2))}")
                elif x < 0.8:
                    self.line(f"remove({n}, {self.expr(k, 2)})")
                elif v in NUMBERS + ["f32"]:
                    key = self.pick(INTS[:6]) if k in WHOLE else self.pick(STRS) if k == STR else self.expr(k, 0)
                    self.line(f"{n}[{key}] = {self.put(v, 1)}")
                    self.line(f"{n}[{key}] {self.pick('&^|' if v == INT else '+-*')}= {self.expr(val(v), 2)}")
        elif k in (22, 26, 27, 28):
            n, t = self.some("[")
            el = t[1:-1]
            x = self.r.random()
            if n[0] == "[":
                return
            if x < 0.2:
                self.line(f"reverse({n})")
            elif val(el) in NUMBERS + [STR] and x < 0.5:
                self.line(f"sort({n})")
            else:
                f = self.fun([el, el], BOOL, 2) if self.chance(0.4) else self.fun([el], self.pick(WHOLE + [FLOAT, STR]), 2)
                self.line(f"sort_by({n}, {f})")
        elif k == 23 and not deep:
            i = self.name("i")
            x = self.r.random()
            n, t = self.some("[") if x < 0.75 else self.some("{")
            if t[0] == "{":
                n, t = f"keys({n})", "[" + t[1:-1].split(": ", 1)[0] + "]"
            elif x < 0.2:
                n, t = f"cut({self.expr(STR, 2)})", "[int]"
            self.line(f"for {i} in {n} {{")
            self.scopes.append({i: (val(t[1:-1]), False)})
            self.loop_body(8)
            self.scopes.pop()
            self.line("}")
        elif k == 24:
            self.let()
        elif self.ret is not False and len(self.scopes) > 2 and self.chance(0.4):
            self.line("return" + (f" {self.wrap(self.ret, self.expr(self.ret, 2))}" if self.ret else ""))
        else:
            self.assign()

    def for_loop(self):
        i = self.pick(["i", "j", self.name("i")])
        x = self.r.random()
        n = self.r.randrange(1, 7)
        t = INT
        if x < 0.45:
            rng = f"0..{n}"
        elif x < 0.55:  # the bound is a variable that the body may change
            b = self.name("b")
            self.line(f"var {b} = {n}")
            self.declare(b, INT, True)
            rng = f"{self.r.randrange(0, 2)}..{self.pick([b, b + ' + 1', b + ' - 1'])}"
            n += 1
        elif x < 0.65:
            t, top = self.pick([(INT, 2**31 - 1), (LONG, 2**63 - 1), (U64, 2**64 - 1)])
            rng = f"{top - n}..{top}" if t != U64 else f"u64({top - n})..{top}"
        elif x < 0.75:
            t, top = self.pick([(INT, 2**31), (LONG, 2**63)])
            rng = f"-{top}..-{top - n}"
        elif x < 0.85:
            t = self.pick([LONG, U64])
            rng = f"({self.expr(t, 2)}) & 3..({self.expr(t, 2)}) & 7"
            n = 7
        else:
            rng = f"({self.expr(INT, 2)}) & 3..({self.expr(INT, 2)}) & 7"
            n = 7
        self.line(f"for {i} in {rng} {{")
        self.scopes.append({i: (t, False)})
        self.loop_body(n)
        self.scopes.pop()
        self.line("}")

    def loop_body(self, n):
        old, loop = self.mult, self.looping
        self.mult *= n
        self.looping = True
        self.ind += 1
        self.scopes.append({})
        for _ in range(self.r.randrange(1, 5)):
            self.stmt()
        if self.chance(0.35):
            self.line(f"if {self.expr(BOOL, 2)} {{")
            self.line("    " + self.pick(["break", "continue"]))
            self.line("}")
            for _ in range(self.r.randrange(0, 3)):
                self.stmt()
        self.scopes.pop()
        self.ind -= 1
        self.mult, self.looping = old, loop

    def show(self, e, t, depth=2):
        if val(t) in SCALARS + self.plain():
            self.line(f"print({e})")
        elif t[0] == "[":
            self.line(f"print(len({e}))")
            if depth:
                i = self.name("i")
                self.line(f"for {i} in 0..len({e}) {{")
                self.ind += 1
                self.show(f"{e}[{i}]", t[1:-1], depth - 1)
                self.ind -= 1
                self.line("}")
        elif t[0] == "{":
            k = self.name("k")
            self.line(f"for {k} in keys({e}) {{")
            self.ind += 1
            self.line(f"print({k})")
            self.show(f"{e}[{k}]", t[1:-1].split(": ", 1)[1], depth - 1)
            self.ind -= 1
            self.line("}")
        elif t in self.enums:
            self.line(f"match {e} {{")
            self.ind += 1
            for v, ts in self.enums[t]:
                xs = [self.name("x") for _ in ts]
                self.line(v + (f"({', '.join(xs)})" if ts else "") + " => {")
                self.ind += 1
                self.line(f'print("{v}")')
                if depth > 0:
                    for x, ty in zip(xs, ts):
                        self.show(x, ty, depth - 1)
                self.ind -= 1
                self.line("}")
            self.ind -= 1
            self.line("}")
        elif depth:
            for f, ft in self.structs[t]:
                self.show(f"{e}.{f}", ft, depth - 1)

    def func(self, name, params, ret, size):
        self.scopes = [{}]
        self.mult, self.cost, self.ret, self.keep = 1, 1, ret, set()
        ps = [(self.name("p"), t) for t in params]
        for n, t in ps:
            self.declare(n, t, False)
        self.line(f"fn {name}({', '.join(f'{n}: {t}' for n, t in ps)})" + (f" -> {ret}" if ret else "") + " {")
        self.ind += 1
        self.scopes.append({})
        for _ in range(size):
            self.stmt()
        if name == "main":
            for n, t in list(self.scopes[-1].items()):
                self.show(n, t[0])
        if ret:
            self.line(f"return {self.wrap(ret, self.expr(ret, 3))}")
        self.ind -= 1
        self.line("}")
        if name != "main":
            self.funcs.append((name, params, ret, self.cost))

    def program(self):
        for _ in range(self.r.randrange(6)):
            if self.chance(0.5):
                n = self.name("E")
                vs = [(self.name("V"), [])] + [(self.name("V") if self.chance(0.9) or k else "Nil", []) for k in range(self.r.randrange(0, 7))]
                if self.chance(0.65):
                    vs[0] = (vs[0][0], [self.pick(SCALARS + list(SMALL)) for _ in range(self.r.randrange(0, 3))])
                    for k in range(1, len(vs)):
                        ty = lambda: self.pick([self.item(1), self.item(1), n, f"[{n}]", "{str: " + n + "}"])
                        vs[k] = (vs[k][0], [ty() for _ in range(self.r.randrange(0, 4))] if self.chance(0.7) else [])
                self.enums[n] = vs
                self.line(f"enum {n} {{")
                for v, ts in vs:
                    self.line(f"    {v}" + (f"({', '.join(ts)})" if ts else ""))
                self.line("}")
                continue
            n = self.name("S")
            fs = [(self.name("f"), self.item(1)) for _ in range(self.r.randrange(0, 8))]
            self.structs[n] = fs
            self.line(f"struct {n} {{")
            for f, t in fs:
                self.line(f"    {f}: {t}")
            self.line("}")
        # at: a number that the compiler does not know, as it refuses an index that is always out of range (FDG0030)
        self.out += ["fn at(i: int) -> int {", "    return i", "}",
                     "fn cut(s: str) -> str {", "    if len(s) > 40 {", "        return slice(s, 0, 40)", "    }", "    return s", "}",
                     "fn tick(a: [int]) -> int {", "    if len(a) < 24 {", "        push(a, len(a))", "    }", "    a[0] = (a[0] & 1023) + 1", "    return a[0]", "}"]
        for _ in range(self.r.randrange(1, 6)):
            ps = [self.type() for _ in range(self.r.randrange(0, 9 if self.chance(0.2) else 4))]
            self.func(self.name("f"), ps, self.type() if self.chance(0.85) else None, self.r.randrange(1, 7))
        self.func("main", [], None, self.r.randrange(6, 16))
        return "\n".join(self.out) + "\n"


def run(cmd, timeout):
    try:
        p = subprocess.run(cmd, capture_output=True, timeout=timeout)
        return p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        return "timeout", b"", b""


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--seed", type=int, default=1)
    a.add_argument("--count", type=int, default=200)
    a.add_argument("--start", type=int, default=0)
    a.add_argument("--jobs", type=int, default=2)
    a.add_argument("--max-seconds", type=float, default=600)
    a.add_argument("--dir", default="/tmp/fledge-fuzz")
    a.add_argument("--aot", action="store_true", help="also compare `fledge build`")
    a.add_argument("--interpret", action="store_true", help="also compare `fledge run --interpret`")
    a.add_argument("--no-release", action="store_true", help="do not compare `fledge build --release`")
    a.add_argument("--show", type=int)
    a.add_argument("--fledge", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "../target/release/fledge"))
    o = a.parse_args()
    o.fdg = os.path.abspath(o.fledge)
    make = lambda i: Gen(f"{o.seed}/{i}").program()
    if o.show is not None:
        print(make(o.show), end="")
        return 0
    os.makedirs(o.dir, exist_ok=True)
    end = time.time() + o.max_seconds

    def one(i):
        if time.time() > end:
            return None
        base = os.path.join(o.dir, f"p{o.seed}_{i}")
        with open(base + ".fdg", "w") as f:
            f.write(make(i))
        first = run([o.fdg, "run", base + ".fdg"], 20)
        bad = None
        if first[0] not in (0, 101):
            bad = f"fledge run: {first[0]} {(first[1] + first[2])[-400:]!r}"
        else:
            if o.interpret:
                other = run([o.fdg, "run", "--interpret", base + ".fdg"], 60)
                if other != first:
                    bad = f"run --interpret differs: exit {first[0]} / {other[0]}, stdout {len(first[1])} / {len(other[1])} bytes, stderr {first[2][-200:]!r} / {other[2][-200:]!r}"
            for flags in ([] if o.no_release or bad else [["--release"]]) + ([[]] if o.aot and not bad else []):
                b = run([o.fdg, "build", *flags, base + ".fdg", "-o", base + ".bin"], 120)
                if b[0] != 0:
                    bad = f"build {flags}: {b[0]} {(b[1] + b[2])[-400:]!r}"
                    break
                other = run([base + ".bin"], 20)
                os.remove(base + ".bin")
                if other != first:
                    bad = f"build {flags} differs: exit {first[0]} / {other[0]}, stderr {first[2][-200:]!r} / {other[2][-200:]!r}"
                    break
        if bad:
            print(f"{base}.fdg: {bad}", flush=True)
            return "bad"
        os.remove(base + ".fdg")
        return first[2].decode(errors="replace").split('"code":"')[1][:4] if first[0] else "ok"

    with ThreadPoolExecutor(o.jobs) as ex:
        res = list(ex.map(one, range(o.start, o.start + o.count)))
    tally = {}
    for r in res:
        tally["not run" if r is None else r] = tally.get("not run" if r is None else r, 0) + 1
    print(f"seed {o.seed}: " + ", ".join(f"{k} {v}" for k, v in sorted(tally.items())))
    return 1 if tally.get("bad") else 0


if __name__ == "__main__":
    sys.exit(main())
