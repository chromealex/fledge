# Writes std/simd.fdg: python3 tools/simd_gen.py std/simd.fdg && fledge fmt std/simd.fdg
import sys
TYPES = [("f64x2", "f64", 2), ("f64x4", "f64", 4), ("f32x4", "f32", 4), ("f32x8", "f32", 8), ("i64x2", "long", 2), ("i32x4", "int", 4), ("u8x16", "u8", 16)]
L = "abcdefghijklmnop"
out = []
w = out.append
w("""// Standard module `simd`: vectors of 2 to 16 numbers that one instruction works on. Page: fledge spec simd
// f64x2, f64x4, f32x4, f32x8, i64x2, i32x4 and u8x16 are values like numbers (copied, never shared). Each lane follows the
// rules of its number type (spec/numbers.md), so every mode gives the same bits; release builds use the vector
// instructions of the processor. Calls on a vector need no `simd.`: sum(v), lt(a, b), select(m, a, b).
""")
def zero(e): return "0.0" if e.startswith("f") else "0"
for t, e, n in TYPES:
    # a lane of u8 is read as an int and must fit in 0..255 when stored (spec/numbers.md)
    v = "int" if e == "u8" else e
    ls = L[:n]
    m = f"{t}_mask"
    w(f"// {n} lanes of {e}")
    w(f"value struct {t} {{\n\t{', '.join(ls)}: {e}\n}}\n")
    w(f"// which lanes of a {t} a comparison chose\nvalue struct {m} {{\n\t{', '.join(ls)}: bool\n}}\n")
    mk = lambda parts, ty=t: f"{ty} {{ " + ", ".join(f"{l}: {p}" for l, p in zip(ls, parts)) + " }"
    w(f"// the vector of these lanes; simd.{t}(x) has x in every lane")
    w(f"fn {t}({', '.join(ls)}: {v}) -> {t} = {mk(list(ls))}\n")
    w(f"fn {t}_splat(x: {v}) -> {t} = {mk(['x']*n)}\n")
    w(f"// items i to i+{n-1} of a\nfn {t}_load(a: [{e}], i: int) -> {t} = {mk([f'a[i+{k}]' if k else 'a[i]' for k in range(n)])}\n")
    w(f"// writes the lanes to items i to i+{n-1} of a\nfn {t}_store(v: {t}, a: [{e}], i: int) {{")
    for k, l in enumerate(ls): w(f"\ta[i{'+'+str(k) if k else ''}] = v.{l}")
    w("}\n")
    for op in ("+-" if e == "u8" else "+-*/"):
        w(f"fn {op}(x: {t}, y: {t}) -> {t} = {mk([f'x.{l}{op}y.{l}' for l in ls])}")
        w(f"fn {op}(x: {t}, y: {v}) -> {t} = {mk([f'x.{l}{op}y' for l in ls])}")
        w(f"fn {op}(x: {v}, y: {t}) -> {t} = {mk([f'x{op}y.{l}' for l in ls])}")
    if e == "u8":
        for op in "&|^":
            w(f"fn {op}(x: {t}, y: {t}) -> {t} = {mk([f'x.{l}{op}y.{l}' for l in ls])}")
    else:
        w(f"fn -(x: {t}) -> {t} = {mk([f'-x.{l}' for l in ls])}")
    w(f"fn ==(x: {t}, y: {t}) -> bool = {'&&'.join(f'x.{l}==y.{l}' for l in ls)}\n")
    # lane access
    chain = " : ".join(f"i=={k} ? v.{l}" for k, l in enumerate(ls[:-1]))
    w(f"// lane i, from 0\nfn [](v: {t}, i: int) -> {v} = i>=0&&i<{n} ? ({chain} : v.{ls[-1]}) : _{t}_lane(i)\n")
    w(f"fn _{t}_lane(i: int) -> {v} {{\n\tlet none: [{e}] = array({n}, {zero(e)})\n\treturn none[i]\n}}\n")
    w(f"// the sum of the lanes, added from the first\nfn {t}_sum(v: {t}) -> {v} = {'+'.join(f'v.{l}' for l in ls)}\n")
    for f in ["min", "max"]:
        w(f"fn {t}_{f}(x: {t}, y: {t}) -> {t} = {mk([f'{f}(x.{l}, y.{l})' for l in ls])}")
    if e != "u8":
        w(f"fn {t}_abs(v: {t}) -> {t} = {mk([f'abs(v.{l})' for l in ls])}")
    else:
        w(f"// lane k is lane idx[k] of v, for a table lookup or a permutation; an index past 15 is an error")
        w(f"fn {t}_shuffle(v: {t}, idx: {t}) -> {t} = {mk([f'v[idx.{l}]' for l in ls])}")
    if e.startswith("f"):
        w(f"fn {t}_sqrt(v: {t}) -> {t} = {mk([f'sqrt(v.{l})' for l in ls])}")
        w(f"fn {t}_floor(v: {t}) -> {t} = {mk([f'floor(v.{l})' for l in ls])}")
    w("")
    for f, op in [("lt", "<"), ("le", "<="), ("gt", ">"), ("ge", ">="), ("eq", "=="), ("ne", "!=")]:
        w(f"fn {t}_{f}(x: {t}, y: {t}) -> {m} = {mk([f'x.{l}{op}y.{l}' for l in ls], m)}")
    w("")
    w(f"// lanes of a where the mask is true, else of b\nfn {m}_select(k: {m}, x: {t}, y: {t}) -> {t} = {mk([f'k.{l} ? x.{l} : y.{l}' for l in ls])}\n")
    w(f"fn {m}_any(k: {m}) -> bool = {'||'.join(f'k.{l}' for l in ls)}")
    w(f"fn {m}_all(k: {m}) -> bool = {'&&'.join(f'k.{l}' for l in ls)}")
    w(f"// how many lanes are true\nfn {m}_count(k: {m}) -> int = {'+'.join(f'int(k.{l})' for l in ls)}")
    w(f"// lane i, from 0\nfn [](k: {m}, i: int) -> bool = i>=0&&i<{n} ? ({' : '.join(f'i=={j} ? k.{l}' for j, l in enumerate(ls[:-1]))} : k.{ls[-1]}) : _{t}_lane(i)=={zero(e)}")
    for op, j in [("&", "&&"), ("|", "||")]:
        w(f"fn {op}(x: {m}, y: {m}) -> {m} = {mk([f'x.{l}{j}y.{l}' for l in ls], m)}")
    w(f"fn ~(x: {m}) -> {m} = {mk([f'!x.{l}' for l in ls], m)}")
    w(f"fn ==(x: {m}, y: {m}) -> bool = {'&&'.join(f'x.{l}==y.{l}' for l in ls)}\n")
open(sys.argv[1], "w").write("\n".join(out))
