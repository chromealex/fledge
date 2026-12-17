# Walks a tree of 20,000 files; prints their number and total size.
import os, sys

n = total = 0
for d, _, files in os.walk(sys.argv[1] + "/tree"):
    for f in files:
        n += 1
        total += os.path.getsize(os.path.join(d, f))
print(n, total)
