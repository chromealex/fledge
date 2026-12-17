"""Writes big.txt, 20 MB of text lines, into the folder given."""
import os, sys

with open(os.path.join(sys.argv[1], "big.txt"), "w") as f:
    for i in range(400_000):
        f.write(f"line {i:08d} of the text that a program writes to its output\n")
