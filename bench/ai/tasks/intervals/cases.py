import random


def visible():
    return [("1 3\n8 10\n2 6\n15 18\n6 7\n", []), ("5 5\n", [])]


def hidden():
    r = random.Random(5)
    out = [("", []), ("\n\n", []), ("3 4\n1 2\n2 3\n", []), ("-5 -1\n-1 0\n10 10\n10 10\n", []),
           ("-1000000000000000 1000000000000000\n0 0\n", []), ("1 10\n2 3\n4 5\n", [])]
    for n, span, size in [(20, 100, 10), (1000, 10 ** 6, 5000), (200000, 10 ** 15, 10 ** 9), (5000, 10 ** 15, 10 ** 13)]:
        lines = []
        for _ in range(n):
            a = r.randint(-span, span)
            b = min(span, a + r.randint(0, size))
            lines.append(f"{a} {b}" + r.choice(["", " ", "  "]))
        out.append(("\n".join(lines) + "\n", []))
    return out
