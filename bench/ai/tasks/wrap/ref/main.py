import re
import sys

width = int(sys.argv[1])
paras = []
cur = []
for line in sys.stdin.read().split("\n"):
    words = re.split(r"[ \t\r]+", line.strip(" \t\r"))
    words = [w for w in words if w]
    if words:
        cur.extend(words)
    elif cur:
        paras.append(cur)
        cur = []
if cur:
    paras.append(cur)


def lines_of(words):
    lines, line = [], []
    size = 0
    for w in words:
        if line and size + 1 + len(w.encode()) > width:
            lines.append(line)
            line, size = [], 0
        size += len(w.encode()) + (1 if line else 0)
        line.append(w)
    lines.append(line)
    return lines


out = []
for p in paras:
    ls = lines_of(p)
    text = []
    for i, line in enumerate(ls):
        if i == len(ls) - 1 or len(line) == 1:
            text.append(" ".join(line))
            continue
        gaps = len(line) - 1
        spaces = width - sum(len(w.encode()) for w in line)
        s = ""
        for j, w in enumerate(line[:-1]):
            s += w + " " * (spaces // gaps + (1 if j < spaces % gaps else 0))
        text.append(s + line[-1])
    out.append("\n".join(text))
if out:
    print("\n\n".join(out))
