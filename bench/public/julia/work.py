import sys


def fib(n):
    return n if n < 2 else fib(n - 1) + fib(n - 2)


def quick(a, lo, hi):
    i, j = lo, hi
    pivot = a[(lo + hi) // 2]
    while i <= j:
        while a[i] < pivot:
            i += 1
        while a[j] > pivot:
            j -= 1
        if i <= j:
            a[i], a[j] = a[j], a[i]
            i += 1
            j -= 1
    if lo < j:
        quick(a, lo, j)
    if i < hi:
        quick(a, i, hi)


def run(task, n, rounds):
    if task == "iteration_pi_sum":
        last, total = 1.0, 0.0
        for _ in range(rounds):
            stop = n + int(last)
            last = 0.0
            for i in range(1, stop):
                k = float(i)
                last += 1.0 / (k * k)
            total += last
        return total
    if task == "recursion_fibonacci":
        last = total = 0
        for _ in range(rounds):
            last = fib(n + last % 5)
            total += last
        return total
    a = [0.0] * n
    seed, digest = 17, 0
    for _ in range(rounds):
        for i in range(n):
            seed = seed * 48271 % 2147483647
            a[i] = seed / 2147483648.0
        quick(a, 0, n - 1)
        for i, x in enumerate(a, 1):
            digest += int(x * 2147483648.0) * i
        digest %= 2147483647
    return digest


print(run(sys.argv[1], int(sys.argv[2]), int(sys.argv[3])))
