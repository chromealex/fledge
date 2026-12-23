import random


def visible():
    return [("deploy: build test\ntest: build\nbuild: fetch\ndocs:\n", []), ("a: b\nb: a\n", [])]


def hidden():
    r = random.Random(6)
    out = [("", []), ("x:\n", []), ("a: a\n", []), ("b : c c\nb:a\n  c:   \n", []), ("z: y\ny: x\nx: w\n", []),
           ("a: b\nb: c\nc: d\nd: b\n", []), ("a1: a10 a2\na2:\na10: a2\n", [])]
    for n, k, cyc in [(30, 3, False), (500, 4, False), (3000, 3, False), (3000, 3, True), (200, 10, False)]:
        names = [f"t{r.randint(0, 10 ** 6)}_{i}" for i in range(n)]
        r.shuffle(names)
        lines = []
        for i, nm in enumerate(names):
            deps = [names[j] for j in r.sample(range(i), min(i, r.randint(0, k)))] if i else []
            lines.append(f"{nm}:" + r.choice([" ", "  ", ""]) + " ".join(deps))
        if cyc:
            lines.append(f"{names[3]}: {names[-1]}")
        r.shuffle(lines)
        out.append(("\n".join(lines) + "\n", []))
    return out
