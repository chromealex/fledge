# Parses a million times with offsets; prints the sum of their seconds.
import datetime as dt, sys

total = 0
for line in open(sys.argv[1] + "/times.txt"):
    total += int(dt.datetime.strptime(line.rstrip("\n"), "%Y-%m-%dT%H:%M:%S%z").timestamp())
print(total)
