import re
import sys

n = int(sys.argv[1])
counts = {}
for w in re.findall(r"[A-Za-z]+", sys.stdin.read()):
    w = w.lower()
    counts[w] = counts.get(w, 0) + 1
for w, c in sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))[:n]:
    print(w, c)
