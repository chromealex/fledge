import random


def visible():
    return [("The cat and the hat. THE END, and that's it!\n", ["3"]),
            ("one\n", ["5"])]


def hidden():
    r = random.Random(1)
    words = ["alpha", "beta", "Gamma", "delta", "eps", "zeta", "eta", "theta", "iota", "kappa", "a", "I"]
    out = [("", ["2"]), ("123 456 -- !!\n", ["1"]), ("b a c b a b\n", ["10"]), ("x1y2z3 x y\tz\r\nX\n", ["2"]),
           ("don't stop—won't stop; ÜBER über\n", ["4"])]
    for n in (1, 3, 7, 20):
        text = []
        for _ in range(400 * n):
            w = r.choice(words)
            if r.random() < 0.3:
                w = w.upper()
            text.append(w + r.choice([" ", " ", "\n", ", ", ".", "-", "  ", "'"]))
        out.append(("".join(text), [str(n)]))
    big = " ".join(f"w{chr(97 + i % 26)}{chr(97 + i // 26 % 26)}" for i in range(60000))
    out.append((big, ["5"]))
    return out
