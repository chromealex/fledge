from collections import Counter
c = Counter()
x = 1
for _ in range(5_000_000):
    x = x * 48271 % 2147483647
    c[x % 100_000] += 1
print(" ".join([str(len(c))] + [str(n) for _, n in c.most_common(5)]))
