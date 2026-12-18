# Filters, changes and adds up five million numbers, 20 times with another limit.
xs = [i * 7919 % 1000003 for i in range(5000000)]
total = 0
for r in range(1, 21):
    low = r * 40000
    total += sum(x * r % 1000 for x in xs if x > low)
print(total)
