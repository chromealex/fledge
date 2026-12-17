# Writes a million lines of CSV into one text, then splits, changes and joins them.
lines = []
x = 42
for i in range(1000000):
    x = (x * 1103515245 + 12345) % 2147483648
    lines.append(f"{i},item{x % 5000},{x // 5000 % 1000}\n")
csv = "".join(lines)
print(len(csv))

total = 0
out = []
for line in csv.strip().split("\n"):
    cells = line.split(",")
    price = int(cells[2])
    if price >= 100:
        total += price
        out.append(cells[1].upper() + "=" + cells[2])
result = ";".join(out)
print(total)
print(len(result))
print(result[:60])
