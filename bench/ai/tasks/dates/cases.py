import datetime
import random


def visible():
    return [("2024-01-01 2024-03-01\n2023-01-01 2024-01-01\n2000-02-28 2000-03-01\n2010-06-15 2030-06-15\n", [])]


def hidden():
    r = random.Random(3)
    fixed = ["1900-02-28 1900-03-01", "2100-02-28 2100-03-01", "1899-12-31 1901-01-01", "2024-03-01 2024-01-01",
             "2030-06-15 2010-06-15", "0001-01-01 9999-12-31", "9999-12-31 0001-01-01", "1600-02-28 1600-03-01",
             "1700-02-28 1700-03-01", "2000-01-01 2000-01-01", "1999-12-31 2000-01-01", "2400-02-29 2400-03-01"]
    lo, hi = datetime.date(1, 1, 1).toordinal(), datetime.date(9999, 12, 31).toordinal()
    rand = []
    for _ in range(300):
        a = datetime.date.fromordinal(r.randint(lo, hi))
        b = datetime.date.fromordinal(r.randint(lo, hi)) if r.random() < 0.5 else \
            datetime.date.fromordinal(min(hi, max(lo, a.toordinal() + r.randint(-800, 800))))
        rand.append(f"{a.year:04}-{a.month:02}-{a.day:02} {b.year:04}-{b.month:02}-{b.day:02}")
    return [("\n".join(fixed) + "\n", []), ("\n".join(rand) + "\n\n", [])]
