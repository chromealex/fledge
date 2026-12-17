"""Writes a tree of 20,000 small files into tree/ in the folder given: 20 folders, 10 below each, 100 files in each."""
import os, random, sys

rnd = random.Random(5)
root = os.path.join(sys.argv[1], "tree")
for a in range(20):
    for b in range(10):
        d = os.path.join(root, f"dir{a:02}", f"sub{b}")
        os.makedirs(d)
        for c in range(100):
            with open(os.path.join(d, f"file{c:03}.txt"), "wb") as f:
                f.write(b"x" * rnd.randint(0, 2000))
