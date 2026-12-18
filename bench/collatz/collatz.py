best = 0
best_n = 0
for i in range(1, 5000000):
    n = i
    steps = 0
    while n != 1:
        if n & 1 == 0:
            n >>= 1
        else:
            n = 3 * n + 1
        steps += 1
    if steps > best:
        best = steps
        best_n = i
print(best_n)
