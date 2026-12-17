n = 800
a = [float(i % 7) for i in range(n * n)]
b = [float(i % 5) for i in range(n * n)]
c = [0.0] * (n * n)
for i in range(n):
    for k in range(n):
        x = a[i * n + k]
        for j in range(n):
            c[i * n + j] += x * b[k * n + j]
print(int(sum(c)))
