"""Writes times.txt: a million times with offsets, such as 2023-11-14T22:13:20+0530, the same on every run."""
import datetime as dt, os, random, sys

random.seed(1)
lines = []
for i in range(1_000_000):
    t = 1_700_000_000 + i * 7919
    off = random.randrange(-12 * 4, 14 * 4) * 15
    z = dt.timezone(dt.timedelta(minutes=off))
    lines.append(dt.datetime.fromtimestamp(t, z).strftime("%Y-%m-%dT%H:%M:%S%z"))
open(os.path.join(sys.argv[1], "times.txt"), "w").write("\n".join(lines) + "\n")
