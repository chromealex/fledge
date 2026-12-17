# 50 million dice of 1 to 100 from a seeded generator; prints ten times their mean.
import random

random.seed(42)
n = 50_000_000
total = 0
for _ in range(n):
    total += random.randint(1, 100)
print((total * 10 + n // 2) // n)
