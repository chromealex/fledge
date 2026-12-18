import sys
s = set()
x = 1
for _ in range(2_000_000):
    x = x * 48271 % 2147483647
    s.add(x % 1_000_000)
hits = 0
for _ in range(2_000_000):
    x = x * 48271 % 2147483647
    if x % 1_000_000 in s:
        hits += 1
for _ in range(500_000):
    x = x * 48271 % 2147483647
    s.discard(x % 1_000_000)
print(len(s), hits)
