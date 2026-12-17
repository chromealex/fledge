# 50 million floats from 0 to 1; prints a hundred times their mean.
import random

random.seed(7)
n = 50_000_000
total = 0.0
for _ in range(n):
    total += random.random()
print(int(total / n * 100.0 + 0.5))
