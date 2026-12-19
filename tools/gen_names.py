#!/usr/bin/env python3
"""Writes src/names.txt, the table with which src/pkg.rs finds file names that a system may take for one name.
Needs Python 3.15 (Unicode 17). Usage: python3.15 tools/gen_names.py [--check]   (--check: exits with 1 if it differs)

Lines, all numbers hexadecimal:
  FROM TO...    the character FROM stands for TO...: decomposed, without case (full case folding, also by its upper
                case), and nothing at all for characters that cannot be seen
  +A B          A to B are marks that follow a letter (combining class over 0)
  -A B          A to B are no characters in this version of Unicode
Hangul syllables are not listed: src/pkg.rs takes them apart by the rule of the standard.
"""
import sys, unicodedata as u
from pathlib import Path

if u.unidata_version != "17.0.0":
    sys.exit(f"needs the Unicode 17 tables of Python 3.15, this Python has {u.unidata_version}")

IOTA = "\u0345"  # its place among the marks counts, so src/pkg.rs folds it after it has sorted them
HIDDEN = {0x34F, 0x115F, 0x1160, 0x17B4, 0x17B5, 0x3164, 0xFFA0, *range(0x180B, 0x1810), *range(0xFE00, 0xFE10), *range(0xE0100, 0xE01F0)}


def key(c):
    if u.category(c) == "Cf" or ord(c) in HIDDEN:
        return ""
    s = u.normalize("NFD", c)
    while True:
        t = "".join(x if x == IOTA else u.normalize("NFD", x.casefold().upper().casefold()) for x in s)
        if t == s:
            return s
        s = t


def ranges(sign, has):
    out, start = [], None
    for n in range(0x110001):
        if n < 0x110000 and has(chr(n)):
            start = n if start is None else start
        elif start is not None:
            out.append(f"{sign}{start:x} {n - 1:x}")
            start = None
    return out


lines = [f"# Unicode {u.unidata_version}; made by tools/gen_names.py, which explains it. Do not edit."]
for n in range(0x110000):
    c = chr(n)
    if 0xAC00 <= n <= 0xD7A3 or u.category(c) in ("Cn", "Cs"):
        continue
    k = key(c)
    if k != c:
        lines.append(" ".join(f"{ord(x):x}" for x in (c, *k)))
lines += ranges("+", u.combining) + ranges("-", lambda c: u.category(c) == "Cn")
text = "\n".join(lines) + "\n"
f = Path(__file__).resolve().parent.parent / "src/names.txt"
if "--check" in sys.argv:
    sys.exit(0 if f.read_text() == text else "src/names.txt is not what tools/gen_names.py makes")
f.write_text(text)
print(len(lines), "lines,", len(text), "bytes")
