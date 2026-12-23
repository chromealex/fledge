import sys

ivs = sorted(tuple(map(int, line.split())) for line in sys.stdin.read().split("\n") if line.strip())
merged = []
for a, b in ivs:
    if merged and a <= merged[-1][1]:
        merged[-1][1] = max(merged[-1][1], b)
    else:
        merged.append([a, b])
out = [f"{a} {b}" for a, b in merged]
out.append(f"total {sum(b - a for a, b in merged)}")
print("\n".join(out))
