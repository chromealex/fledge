import heapq
h = []
x = 1
total = 0
for i in range(2_000_000):
    x = x * 48271 % 2147483647
    heapq.heappush(h, x % 1_000_000_000)
    if i % 2 == 1:
        total += heapq.heappop(h)
prev = -1
ok = True
while h:
    v = heapq.heappop(h)
    if v < prev:
        ok = False
    prev = v
    total += v
print(total, "true" if ok else "false")
