import heapq
import sys

deps = {}
for line in sys.stdin.read().split("\n"):
    if not line.strip():
        continue
    name, _, rest = line.partition(":")
    name = name.strip()
    deps.setdefault(name, set())
    for d in rest.split():
        deps.setdefault(d, set())
        deps[name].add(d)
users = {n: [] for n in deps}
waiting = {}
for n, ds in deps.items():
    waiting[n] = len(ds)
    for d in ds:
        users[d].append(n)
ready = [n for n, c in waiting.items() if c == 0]
heapq.heapify(ready)
order = []
while ready:
    n = heapq.heappop(ready)
    order.append(n)
    for u in users[n]:
        waiting[u] -= 1
        if waiting[u] == 0:
            heapq.heappush(ready, u)
if len(order) != len(deps):
    print("cycle")
elif order:
    print("\n".join(order))
