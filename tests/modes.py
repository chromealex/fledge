"""The programs of tests/modes.sh, and what they print, computed here with integers that have no limit.

modes.py DIR: writes DIR/table.fdg with table.want (results that exist) and DIR/stops.fdg with stops.want (one case
per argument that stops with FDG1017: its name, line and message).
"""
import os, sys

TYPES = {  # name: (smallest, largest)
    "int": (-2**31, 2**31 - 1), "long": (-2**63, 2**63 - 1), "u64": (0, 2**64 - 1),
    "i128": (-2**127, 2**127 - 1), "u128": (0, 2**128 - 1),
}
SMALL = {"i8": (-128, 127), "i16": (-32768, 32767), "u8": (0, 255), "u16": (0, 65535), "u32": (0, 2**32 - 1)}
ALL = {**TYPES, **SMALL}
WORD = {"int": "32", "long": "64", "i128": "128"}


def wrap(v, t):
    lo, hi = ALL[t]
    return (v - lo) % (hi - lo + 1) + lo


def fits(v, t):
    return ALL[t][0] <= v <= ALL[t][1]


def edges(t):
    lo, hi = ALL[t]
    v = [lo, lo + 1, hi, hi - 1, hi // 2 + 1, hi // 3 * 2, 0, 1, 2, 3, 7, 46341 if hi > 40000 else 11]
    if lo < 0:
        v += [-1, -2, -3, lo // 2, lo // 2 - 1]
    if hi > 2**40:
        v += [3037000500, 2**32, 2**32 - 1, 2**31]
    if hi > 2**100:
        v += [2**64, 2**64 - 1, 2**63, 13043817825332782213]
    return sorted(set(v))


OPS = {"+": lambda a, b: a + b, "-": lambda a, b: a - b, "*": lambda a, b: a * b}
lit = lambda v: str(v)


def table():
    """Every operator on every pair of edges, as an expression and as `op=` of a variable, an item and a field."""
    src, want, main = [], [], []
    for t in TYPES:
        e = edges(t)
        src.append(f"struct Box_{t} {{ v: {t} }}")
        for mode in ("unchecked", "checked"):
            for name, op in (("add", "+"), ("sub", "-"), ("mul", "*")):
                f = OPS[op]
                # `checked` of an int is the default, and all of the others wrap in `unchecked`, as without it
                ok = [[fits(f(a, b), t) for b in e] for a in e] if mode == "checked" else None
                fn = f"{mode}_{name}_{t}"
                test = "\t\t\tif ok[i*len(b)+j] {\n" if ok else "\t\t\tif true {\n"
                args = f"a: [{t}], b: [{t}]" + (", ok: [bool]" if ok else "")
                src.append(
                    f"fn {fn}({args}) {{\n\tlet box = Box_{t} {{ v: a[0] }}\n\tlet items = [a[0], a[0]]\n"
                    f"\tfor i in 0..len(a) {{\n\t\tfor j in 0..len(b) {{\n{test}"
                    f"\t\t\t\tlet x = {mode}(a[i]{op}b[j])\n\t\t\t\tvar y = a[i]\n\t\t\t\titems[1] = a[i]\n\t\t\t\tbox.v = a[i]\n"
                    f"\t\t\t\t{mode} {{\n\t\t\t\t\ty {op}= b[j]\n\t\t\t\t\titems[len(items)-1] {op}= b[j]\n\t\t\t\t\tbox.v {op}= b[j]\n\t\t\t\t}}\n"
                    f"\t\t\t\tif x == y && x == items[1] && x == box.v {{ print($\"{{x}}\") }} else {{ print($\"DIFFER {{x}} {{y}} {{items[1]}} {{box.v}}\") }}\n"
                    f"\t\t\t}}\n\t\t}}\n\t}}\n}}"
                )
                call = f"{fn}(e_{t}(), e_{t}()"
                if ok:
                    call += ", [" + ", ".join(str(x).lower() for r in ok for x in r) + "]"
                main.append(call + ")")
                want += [str(wrap(f(a, b), t)) for a in e for b in e if mode == "unchecked" or fits(f(a, b), t)]
        src.append(f"fn e_{t}() -> [{t}] {{\n\treturn [" + ", ".join(lit(v) for v in e) + "]\n}")
        # unary minus and abs
        size = "x" if t[0] == "u" else "unchecked(abs(x))"
        src.append(f"fn one_{t}(a: [{t}]) {{\n\tfor x in a {{\n\t\tprint($\"{{unchecked(-x)}} {{{size}}}\")\n\t}}\n}}")
        main.append(f"one_{t}(e_{t}())")
        want += [f"{wrap(-v, t)} {wrap(abs(v), t)}" for v in e]
    # Loop-carried values under a mask. Empty loops keep all their high bits.
    # A shift reads high bits, so it cannot use a narrow accumulator.
    for t in ("long", "u64"):
        masks = [0, 0xA1234567, 2**32-1, 2**32, -1 if t == "long" else 2**63+1]
        src.append(f"fn masked_{t}(xs: [{t}]) {{\n\tfor a in xs {{\n\t\tfor n in [-1, 0, 1, 2, 7] {{")
        for j, mask in enumerate(masks):
            src.append(f"\t\t\tvar x{j} = a\n\t\t\tvar y{j} = a\n\t\t\tvar z{j} = a")
            src.append(f"\t\t\tfor i in 0..n {{ x{j} = (x{j}*x{j}-a+23)&({mask}) }}")
            src.append(f"\t\t\tfor i in 0..n {{ y{j} = ({mask})&(a-y{j}*17) }}")
            src.append(f"\t\t\tfor i in 0..n {{ z{j} = ((z{j}>>32)+a)&({mask}) }}")
            src.append(f"\t\t\tprint(x{j})\n\t\t\tprint(y{j})\n\t\t\tprint(z{j})")
        src.append("\t\t}\n\t}\n}")
        main.append(f"masked_{t}(e_{t}())")
        for a in edges(t):
            for n in (-1, 0, 1, 2, 7):
                for mask in masks:
                    x = y = z = a
                    for _ in range(n):
                        x = wrap((x*x-a+23) & mask, t)
                        y = wrap((a-y*17) & mask, t)
                        z = wrap(((z>>32)+a) & mask, t)
                    want += [str(x), str(y), str(z)]
    src.append("fn leaf(x: u64) -> u64 { print(x)\n return x }")
    main.append("var w: u64 = 7\n\tfor i in 0..2 { w = (leaf(w)+leaf(1))&0 }\n\tprint(w)")
    want += ["7", "1", "0", "1", "0"]
    # conversions between all types, and into each small type by every way to store
    for a in TYPES:
        for b in TYPES:
            if a == b:
                continue
            src.append(f"fn conv_{a}_{b}(a: [{a}]) {{\n\tfor x in a {{\n\t\tprint(unchecked({b}(x)))\n\t}}\n}}")
            main.append(f"conv_{a}_{b}(e_{a}())")
            want += [str(wrap(v, b)) for v in edges(a)]
            good = [v for v in edges(a) if fits(v, b)]
            src.append(f"fn keep_{a}_{b}(a: [{a}]) {{\n\tfor x in a {{\n\t\tprint(checked({b}(x)))\n\t}}\n}}")
            main.append(f"keep_{a}_{b}([" + ", ".join(lit(v) for v in good) + "])")
            want += [str(v) for v in good]
    for t in SMALL:
        src.append(f"struct Small_{t} {{ v: {t} }}\nenum Held_{t} {{ Some({t}), None }}")
        for a in ("int", "long"):
            src.append(
                f"fn small_{a}_{t}(a: [{a}]) {{\n\tlet xs: [{t}] = [0]\n\tlet m: {{str: {t}}} = {{ \"k\": 0 }}\n\tlet s = Small_{t} {{ v: 0 }}\n"
                f"\tfor x in a {{\n\t\tunchecked {{\n\t\t\txs[0] = x\n\t\t\tpush(xs, x)\n\t\t\tinsert(xs, 1, x)\n\t\t\tm[\"k\"] = x\n\t\t\ts.v = x\n"
                f"\t\t\tlet lit: [{t}] = [x]\n\t\t\tlet made: [{t}] = array(2, x)\n\t\t\tlet via: [{t}] = map([x], y => y)\n\t\t\tlet n = Small_{t} {{ v: x }}\n"
                f"\t\t\tlet held = Held_{t}.Some(x)\n\t\t\tlet h = match held {{\n\t\t\t\tSome(v) => long(v),\n\t\t\t\tNone => 0\n\t\t\t}}\n"
                f"\t\t\tprint($\"{{xs[0]}} {{xs[1]}} {{pop(xs)}} {{m[\"k\"]}} {{s.v}} {{lit[0]}} {{made[1]}} {{via[0]}} {{n.v}} {{h}}\")\n"
                f"\t\t\txs[0] += x\n\t\t\txs[0] *= 3\n\t\t\tprint(xs[0])\n\t\t}}\n\t}}\n}}"
            )
            main.append(f"small_{a}_{t}(e_{a}())")
            for v in edges(a):
                w = wrap(v, t)
                want.append(" ".join([str(w)] * 10))
                want.append(str(wrap((w + v) * 3, t)))
    src.append("fn main() {\n\t" + "\n\t".join(main) + "\n}")
    return "\n".join(src) + "\n", "\n".join(want) + "\n"


def message(t, v):
    if t == "int":
        return "int overflow: the result does not fit in 32 bits; use long"
    if t in WORD:
        return f"{t} overflow: the result does not fit in {WORD[t]} bits"
    return f"{t} overflow: the result is below 0 or does not fit in {128 if t == 'u128' else 64} bits"


def stops():
    """One function per way to overflow; it prints first, so what ran before the stop is compared too."""
    src, want, names = [], [], []

    def case(name, params, args, body, text, line):
        n = sum(s.count("\n") + 1 for s in src)
        src.append(f"fn {name}({params}) {{\n\tprint(\"before\")\n" + body + "\n\tprint(\"after\")\n}")
        names.append((name, args))
        want.append(f"{name} before FDG1017 {n + 2 + line} {text}")

    for t, (lo, hi) in TYPES.items():
        for mode in (("checked", "") if t == "int" else ("checked",)):
            c = mode or "plain"
            q = (lambda x: f"checked({x})") if mode else (lambda x: f"({x})")
            block = (lambda x: f"\tchecked {{\n\t\t{x}\n\t}}") if mode else (lambda x: f"\tif true {{\n\t\t{x}\n\t}}")
            for name, op, a, b in [("add", "+", hi, 1), ("sub", "-", lo, 1), ("mul", "*", hi // 2 + 1, 2)] + ([("add_low", "+", lo, -1), ("mul_low", "*", lo, -1), ("mul_low2", "*", -1, lo), ("mul_both", "*", lo, lo)] if lo else [("mul_both", "*", hi, hi)]):
                p = f"a: {t}, b: {t}"
                args = f"{a}, {b}"
                v = OPS[op](a, b)
                case(f"{c}_{name}_{t}", p, args, f"\tprint({q('a' + op + 'b')})", message(t, v), 1)
                case(f"{c}_{name}_to_{t}", p, args, f"\tvar x = a\n{block('x ' + op + '= b')}\n\tprint(x)", message(t, v), 3)
                case(f"{c}_{name}_item_{t}", p, args, f"\tlet x = [a]\n{block('x[0] ' + op + '= b')}\n\tprint(x[0])", message(t, v), 3)
            if lo:
                case(f"{c}_neg_{t}", f"a: {t}", lit(lo), f"\tprint({q('-a')})", message(t, -lo), 1)
                case(f"{c}_abs_{t}", f"a: {t}", lit(lo), f"\tprint({q('abs(a)')})", message(t, -lo), 1)
            else:
                case(f"{c}_neg_{t}", f"a: {t}", "1", f"\tprint({q('-a')})", message(t, -1), 1)
        for b, (l2, h2) in TYPES.items():
            for k, v in (("high", hi), ("low", lo)):
                if b != t and not fits(v, b):
                    case(f"conv_{k}_{t}_{b}", f"a: {t}", lit(v), f"\tprint(checked({b}(a)))", f"{v} does not fit in {b}", 1)
    # A mask must not hide a checked overflow in the loop.
    for t in ("long", "u64"):
        hi = TYPES[t][1]
        body = "\tvar v = x\n\tfor i in 0..2 { v = (checked(v+1)*v)&0 }\n\tprint(v)"
        case(f"masked_{t}", f"x: {t}", lit(hi), body, message(t, hi+1), 2)
    # the store after `checked` arithmetic still checks, and `unchecked(x)` in a store does not cover the store
    case("store_u8", "a: int", "300", "\tlet x: [u8] = [0]\n\tx[0] = unchecked(a+0)\n\tprint(x[0])", "300 does not fit in u8", 2)
    src.append("fn main() {\n\tmatch args()[0] {\n" + "\n".join(f"\t\t\"{n}\" => {n}({a})" for n, a in names) + "\n\t\t_ => print(\"?\")\n\t}\n}")
    return "\n".join(src) + "\n", "\n".join(want) + "\n"


d = sys.argv[1]
for name, (src, want) in (("table", table()), ("stops", stops())):
    open(os.path.join(d, name + ".fdg"), "w", encoding="utf-8", newline="\n").write(src)
    open(os.path.join(d, name + ".want"), "w", encoding="utf-8", newline="\n").write(want)
