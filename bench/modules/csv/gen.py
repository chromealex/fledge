#!/usr/bin/env python3
"""Writes sales.csv into DIR: a header and 1,000,000 rows (about 60 MB), the same bytes on every machine.
Some notes have commas, quotes and line breaks, so they are quoted. Usage: gen.py DIR [ROWS]"""
import os, sys

rows = int(sys.argv[2]) if len(sys.argv) > 2 else 1_000_000
cities = ["Oslo", "Riga", "Lisbon", "Kyoto", "Austin", "Lagos", "Lima", "Perth", "Quito", "Turku"]
names = ["alice", "bob", "carol", "dave", "erin", "frank", "grace", "heidi"]
notes = ["", "", "", "paid", "cash, card", "said \"later\"", "two\nlines", "refund"]
x = 7
def rnd(n):
    global x
    x = (x * 1103515245 + 12345) & 0x7fffffff
    return (x >> 8) % n
def q(f):
    return '"' + f.replace('"', '""') + '"' if any(c in f for c in ',"\n\r') else f
with open(os.path.join(sys.argv[1], "sales.csv"), "w", newline="") as out:
    out.write("id,name,city,amount,qty,date,note\n")
    for i in range(0, rows, 10000):
        part = []
        for k in range(i, min(rows, i + 10000)):
            part.append("%d,%s,%s,%d.%02d,%d,2026-%02d-%02d,%s\n" % (k + 1, names[rnd(8)] + str(rnd(1000)), cities[rnd(10)],
                        rnd(5000), rnd(100), 1 + rnd(20), 1 + rnd(12), 1 + rnd(28), q(notes[rnd(8)])))
        out.write("".join(part))
