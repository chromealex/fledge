# Reads the wall clock and the monotonic clock 10 million times each.
import time

recent = 0
ok = 0
last = 0
for _ in range(10_000_000):
    if time.time_ns() // 1_000_000 > 1_600_000_000_000:
        recent += 1
    m = time.monotonic_ns()
    if m >= last:
        ok += 1
    last = m
print(recent)
print(ok)
