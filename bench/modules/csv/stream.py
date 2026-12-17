import csv, sys

rows = qty = 0
with open(sys.argv[1] + "/sales.csv", newline="") as f:
    r = csv.reader(f)
    next(r)
    for rec in r:
        rows += 1
        qty += int(rec[4])
print(rows, qty)
