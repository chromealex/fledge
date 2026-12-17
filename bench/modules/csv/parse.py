import csv, sys

with open(sys.argv[1] + "/sales.csv", newline="") as f:
    rows = list(csv.reader(f))
print(len(rows), sum(1 for r in rows if r[6] != ""))
