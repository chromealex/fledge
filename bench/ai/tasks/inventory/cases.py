import random


def visible():
    return [("add apple 5\nadd pear 2\nremove apple 3\nremove pear 4\nadd fig 1\n", []),
            ("add apple 5\nadd pear 2\nreport\nremove apple 5\nreport\nundo\nundo\nreport\nundo\nundo\n", [])]


def hidden():
    r = random.Random(8)
    out = [("", []), ("undo\nreport\n", []), ("add a 1\nremove a 1\nreport\nundo\nreport\n", []),
           ("add a 3\nremove a 5\nundo\nreport\nundo\nundo\n", []), ("add b 2\n\nadd a 2\nreport\nundo\nadd c 1\nundo\nundo\nundo\nreport\n", [])]
    items = ["apple", "pear", "fig", "kiwi", "plum", "lime", "date", "nut_1", "nut_2"]
    for n in (50, 500, 20000):
        lines = []
        for _ in range(n):
            x = r.random()
            if x < 0.4:
                lines.append(f"add {r.choice(items)} {r.randint(1, 1000)}")
            elif x < 0.7:
                lines.append(f"remove {r.choice(items)} {r.randint(1, 1500)}")
            elif x < 0.85:
                lines.append("undo")
            else:
                lines.append("report")
        out.append(("\n".join(lines) + "\n", []))
    return out
