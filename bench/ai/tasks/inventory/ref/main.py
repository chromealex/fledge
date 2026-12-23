import sys

stock = {}
done = []
for line in sys.stdin.read().split("\n"):
    parts = line.split()
    if not parts:
        continue
    cmd = parts[0]
    if cmd == "report":
        left = [n for n in stock.values() if n > 0]
        print(f"report: {len(left)} items, {sum(left)} units")
        continue
    if cmd == "undo":
        if not done:
            print("error: nothing to undo")
        else:
            item, n = done.pop()
            stock[item] -= n
        continue
    item, n = parts[1], int(parts[2])
    if cmd == "add":
        stock[item] = stock.get(item, 0) + n
        done.append((item, n))
    elif cmd == "remove":
        if stock.get(item, 0) < n:
            print(f"error: not enough {item}")
        else:
            stock[item] -= n
            done.append((item, -n))
for item in sorted(stock):
    if stock[item] > 0:
        print(item, stock[item])
