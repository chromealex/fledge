import csv, io

cities = ["Oslo", "Riga", "Lisbon", "Kyoto", "Austin"]
notes = ["", "paid", "cash, card", 'said "later"', "two\nlines"]
out = io.StringIO()
w = csv.writer(out, lineterminator="\n")
w.writerow(["id", "city", "amount", "note"])
for i in range(1_000_000):
    w.writerow([str(i), cities[i % 5], "%d.%d" % (i % 5000, i % 100), notes[i % 5]])
print(len(out.getvalue()))
