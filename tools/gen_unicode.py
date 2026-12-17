#!/usr/bin/env python3
"""Writes the Unicode tables of std/unicode.c from Python's unicodedata (needs Python 3.15: Unicode 17).

Usage: python3.15 tools/gen_unicode.py      (replaces the part between the GENERATED marks)
Tables:
  props  per code point: bits 0-1 width (0, 1, 2), 2 letter, 3 digit, 4 space, 5 may change under NFC,
         6 cased and 7 case-ignorable, as the rule for a final sigma sees them
  ccc    canonical combining class
  upper, lower  2 * delta for a mapping to one code point, 2 * index + 1 for one into case_more
  decomp sorted code point << 20 | start in decomp_cp << 3 | length of its full canonical decomposition (no Hangul)
  comp   sorted pairs (first << 21 | second) that compose, with the result
"""
import os, sys, unicodedata as u

if u.unidata_version != "17.0.0":
    sys.exit(f"needs the Unicode 17 tables of Python 3.15, this Python has {u.unidata_version}")
N = 0x110000
SPACE = {0x9, 0xA, 0xB, 0xC, 0xD, 0x20, 0x85, 0xA0, 0x1680, *range(0x2000, 0x200B), 0x2028, 0x2029, 0x202F, 0x205F, 0x3000}

def canon(c):
    d = u.decomposition(chr(c))
    return [int(x, 16) for x in d.split()] if d and not d.startswith("<") else None

def full(c):
    d = canon(c)
    return [y for x in d for y in full(x)] if d else [c]

HANGUL = range(0xAC00, 0xD7A4)
comp = {}  # (first, second) -> composite, for primary composites
for c in range(N):
    d = canon(c)
    if d and len(d) == 2 and c not in HANGUL and u.normalize("NFC", chr(c)) == chr(c):
        comp[(d[0], d[1])] = c
seconds = {b for (_, b) in comp}

def width(c, cat):
    if cat in ("Mn", "Me", "Cf", "Cc") and c != 0xAD or 0x1160 <= c <= 0x11FF or c == 0x200B:
        return 0
    return 2 if u.east_asian_width(chr(c)) in ("W", "F") else 1

props, ccc = [], []
for c in range(N):
    ch, cat = chr(c), u.category(chr(c))
    if cat == "Cs":
        props.append(1); ccc.append(0); continue
    change = canon(c) is not None and c not in HANGUL or u.combining(ch) != 0 or c in seconds \
        or 0x1161 <= c <= 0x11C2
    cased = (ch + "\u03a3").lower()[-1] == "\u03c2"
    ignorable = not cased and ("A" + ch + "\u03a3").lower()[-1] == "\u03c2"
    props.append(width(c, cat) | (cat[0] == "L") << 2 | (cat == "Nd") << 3 | (c in SPACE) << 4 | change << 5
                 | cased << 6 | ignorable << 7)
    ccc.append(u.combining(ch))

LIMIT = 0x1E980  # no case mappings above this
more, more_at = [], {}
def case(f):
    out = []
    for c in range(LIMIT):
        m = f(chr(c)) if not 0xD800 <= c < 0xE000 else chr(c)
        if len(m) == 1:
            out.append(2 * (ord(m) - c))
        else:
            key = tuple(map(ord, m))
            if key not in more_at:
                more_at[key] = len(more)
                more.extend([len(key), *key])
            out.append(2 * more_at[key] + 1)
    return out
upper, lower = case(str.upper), case(lambda s: s.lower() if s != "Σ" else "σ")

def two_stage(name, vals, ctype):
    """smallest pair of tables for block sizes 2^4..2^10: name_1[c >> s] gives a block, name_2[block << s | c & mask]"""
    best = None
    for s in range(4, 11):
        b, blocks, idx = 1 << s, {}, []
        for i in range(0, len(vals), b):
            blk = tuple(vals[i:i + b]) + (vals[-1],) * (b - len(vals[i:i + b]))
            idx.append(blocks.setdefault(blk, len(blocks)))
        it = "uint8_t" if len(blocks) <= 256 else "uint16_t"
        size = len(idx) * (1 if it == "uint8_t" else 2) + len(blocks) * b * {"uint8_t": 1, "int32_t": 4}[ctype]
        if not best or size < best[0]:
            best = (size, s, it, idx, [v for blk in sorted(blocks, key=blocks.get) for v in blk])
    size, s, it, idx, flat = best
    return size, (f"#define {name.upper()}_SHIFT {s}\n"
            f"static const {it} {name}_1[{len(idx)}] = {{{','.join(map(str, idx))}}};\n"
            f"static const {ctype} {name}_2[{len(flat)}] = {{{','.join(map(str, flat))}}};\n")

out, total = [], 0
for name, vals, t in (("un_props", props, "uint8_t"), ("un_ccc", ccc, "uint8_t"), ("un_upper", upper, "int32_t"), ("un_lower", lower, "int32_t")):
    size, text = two_stage(name, vals, t)
    total += size
    out.append(text)
out.append(f"#define UN_CASE_LIMIT {LIMIT}\nstatic const uint32_t un_case_more[{len(more)}] = {{{','.join(map(str, more))}}};\n")
dec = [(c, full(c)) for c in range(N) if canon(c) and c not in HANGUL]
flat, starts = [], []
for c, d in dec:
    starts.append(c << 20 | len(flat) << 3 | len(d))
    flat.extend(d)
assert max(len(d) for _, d in dec) <= 7 and len(flat) < 1 << 17
out.append(f"static const uint64_t un_decomp[{len(dec)}] = {{{','.join(f'{x}u' for x in starts)}}};\n"
           f"static const uint32_t un_decomp_cp[{len(flat)}] = {{{','.join(map(str, flat))}}};\n")
pairs = sorted((a << 21 | b, c) for (a, b), c in comp.items())
out.append(f"static const uint64_t un_comp_key[{len(pairs)}] = {{{','.join(f'{k}u' for k, _ in pairs)}}};\n"
           f"static const uint32_t un_comp_val[{len(pairs)}] = {{{','.join(str(v) for _, v in pairs)}}};\n")
total += len(dec) * 8 + len(flat) * 4 + len(pairs) * 12 + len(more) * 4

path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "std", "unicode.c")
src = open(path).read()
a, b = src.index("// BEGIN GENERATED"), src.index("// END GENERATED")
body = f"// BEGIN GENERATED by tools/gen_unicode.py from Unicode {u.unidata_version}; {total} bytes. Do not edit.\n" + "".join(out)
open(path, "w").write(src[:a] + body + src[b:])
print(f"tables: {total} bytes", file=sys.stderr)
