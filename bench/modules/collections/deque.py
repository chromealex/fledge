from collections import deque
d = deque()
total = 0
for i in range(10_000_000):
    d.append(i)
    if i % 3 == 0:
        d.appendleft(i)
    if i % 2 == 0:
        total += d.popleft() if d else 0
    if i % 5 == 0:
        total += d.pop() if d else 0
print(len(d), total)
