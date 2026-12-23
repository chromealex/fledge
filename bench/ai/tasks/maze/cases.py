import random


def visible():
    return [("5 3\nS..#.\n.#...\n...#E\n", []), ("3 1\nS#E\n", [])]


def grid(r, w, h, p):
    g = [["#" if r.random() < p else "." for _ in range(w)] for _ in range(h)]
    cells = r.sample([(x, y) for y in range(h) for x in range(w)], 2)
    (sx, sy), (ex, ey) = cells
    g[sy][sx], g[ey][ex] = "S", "E"
    return f"{w} {h}\n" + "".join("".join(row) + "\n" for row in g)


def snake(w, h):
    rows = []
    for y in range(h):
        if y % 2 == 0:
            rows.append(["."] * w)
        else:
            rows.append(["#"] * w)
            rows[-1][w - 1 if y % 4 == 1 else 0] = "."
    rows[0][0] = "S"
    rows[h - 1][w - 1 if (h - 1) % 4 == 0 else 0] = "E"
    return f"{w} {h}\n" + "".join("".join(r) + "\n" for r in rows)


def hidden():
    r = random.Random(4)
    out = [("2 1\nSE\n", []), ("1 2\nS\nE\n", []), ("3 3\nS#.\n##.\n..E\n", [])]
    for w, h, p in [(10, 10, 0.2), (30, 20, 0.3), (50, 50, 0.35), (100, 80, 0.25), (7, 300, 0.2), (300, 7, 0.2)]:
        for _ in range(2):
            out.append((grid(r, w, h, p), []))
    out.append((snake(999, 999), []))
    out.append((grid(r, 1000, 1000, 0.1), []))
    return out
