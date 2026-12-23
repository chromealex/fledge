import sys
from collections import deque

lines = sys.stdin.read().split("\n")
w, h = map(int, lines[0].split())
g = lines[1:1 + h]
for y in range(h):
    for x in range(w):
        if g[y][x] == "S":
            start = (x, y)
dist = [[-1] * w for _ in range(h)]
dist[start[1]][start[0]] = 0
q = deque([start])
answer = -1
while q:
    x, y = q.popleft()
    if g[y][x] == "E":
        answer = dist[y][x]
        break
    for nx, ny in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
        if 0 <= nx < w and 0 <= ny < h and g[ny][nx] != "#" and dist[ny][nx] < 0:
            dist[ny][nx] = dist[y][x] + 1
            q.append((nx, ny))
print(answer)
