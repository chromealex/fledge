"""Writes data.bin: 32 MB of random bytes, the same on every run."""
import os, random, sys

random.seed(1)
open(os.path.join(sys.argv[1], "data.bin"), "wb").write(random.randbytes(32 << 20))
