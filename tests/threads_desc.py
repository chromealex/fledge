#!/usr/bin/env python3
"""Writes a program that sends structs of many shapes to tasks and channels, each next to a text whose length is the
byte of a digit. src/conc.rs gives the runtime the layout of a type as a text ("r 16 2 0 1 8 2|s|..."); in the data
of the JIT and of `fledge build` nothing ends a text, so a number at its end must not be read on into the next one.
Usage: threads_desc.py OUT.fdg"""
import itertools
import sys

VALUES = {"str": '"abc"', "[int]": "[1, 2, 3]", "long": "5", "[str]": '["q"]', "[long]": "[7, 8]", "int": "9", "{str: int}": '{ "k": 4 }'}
items, calls = [], []
for count in (1, 2, 3):
    for types in itertools.product(VALUES, repeat=count):
        n = len(calls)
        fields = "".join(f"\tf{i}: {t}\n" for i, t in enumerate(types))
        made = ", ".join(f"f{i}: {VALUES[t]}" for i, t in enumerate(types))
        checks = "".join("\t\tassert " + (f"v.f{i}=={VALUES[t]}" if t in ("str", "long", "int") else f"len(v.f{i})=={VALUES[t].count(',') + 1}") + "\n" for i, t in enumerate(types))
        text = f"{n:04}" + "x" * (44 + n % 10)  # 48 to 57 bytes: its length, the first byte in memory, reads as 0 to 9
        items.append(f"struct S{n} {{\n{fields}}}\nfn same{n}(s: S{n}) -> S{n} {{\n\treturn s\n}}\n"
                     f"fn go{n}() {{\n\tlet r = wait(spawn same{n}(S{n} {{ {made} }}))\n\tlet c: chan[S{n}] = channel(1)\n"
                     f"\tsend(c, r)\n\tprint(\"{text}\")\n\tif let v = receive(c) {{\n{checks}\t}} else {{\n\t\tassert false\n\t}}\n}}\n")
        calls.append(f"\tgo{n}()\n")
open(sys.argv[1], "w", encoding="utf-8", newline="").write("".join(items) + "fn main() {\n" + "".join(calls) + "}\n")
