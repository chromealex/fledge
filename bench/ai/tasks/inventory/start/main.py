import sys

stock = {}
for line in sys.stdin.read().split("\n"):
    parts = line.split()
    if not parts:
        continue
    cmd, item, n = parts[0], parts[1], int(parts[2])
    if cmd == "add":
        stock[item] = stock.get(item, 0) + n
    elif cmd == "remove":
        if stock.get(item, 0) < n:
            print(f"error: not enough {item}")
        else:
            stock[item] -= n
for item in sorted(stock):
    if stock[item] > 0:
        print(item, stock[item])
