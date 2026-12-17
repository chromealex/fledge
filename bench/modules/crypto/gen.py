"""Writes data.bin: 64 MB of random bytes, the same on every run."""
import os, random, sys

random.seed(1)
open(os.path.join(sys.argv[1], "data.bin"), "wb").write(random.randbytes(64 << 20))
