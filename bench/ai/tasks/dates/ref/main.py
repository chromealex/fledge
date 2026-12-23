import sys

MONTHS = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]


def leap(y):
    return y % 4 == 0 and (y % 100 != 0 or y % 400 == 0)


def days(date):
    y, m, d = (int(x) for x in date.split("-"))
    n = 0
    for year in range(1, y):
        n += 366 if leap(year) else 365
    for month in range(1, m):
        n += MONTHS[month - 1]
        if month == 2 and leap(y):
            n += 1
    return n + d - 1


for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    a, b = line.split()
    print(days(b) - days(a))
