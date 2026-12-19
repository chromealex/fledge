# See walk.fdg.
import json, sys

sys.setrecursionlimit(10000)


def walk(v, n):
    if isinstance(v, dict):
        n[0] += 1
        for k, x in v.items():
            n[6] += len(k.encode())
            walk(x, n)
    elif isinstance(v, list):
        n[1] += 1
        for x in v:
            walk(x, n)
    elif isinstance(v, str):
        n[2] += 1
        n[6] += len(v.encode())
    elif isinstance(v, bool):
        n[4] += 1
    elif v is None:
        n[5] += 1
    else:
        n[3] += 1


text = open(sys.argv[1], encoding="utf-8", newline="").read()
for _ in range(int(sys.argv[2])):
    n = [0] * 7
    walk(json.loads(text), n)
print(*n)
