# See cells.fdg.
import csv, io, sys

csv.field_size_limit(1 << 30)
text = open(sys.argv[1], encoding="utf-8", newline="").read()
for _ in range(int(sys.argv[2])):
    rows = list(csv.reader(io.StringIO(text, newline="")))
    fields = sum(len(r) for r in rows)
    size = sum(len(f.encode()) for r in rows for f in r)
print(len(rows), fields, size)
