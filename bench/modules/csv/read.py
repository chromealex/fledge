import csv, math, sys
from dataclasses import dataclass


@dataclass
class Sale:
    id: int
    name: str
    city: str
    amount: float
    qty: int
    date: str
    note: str


with open(sys.argv[1] + "/sales.csv", newline="") as f:
    sales = [Sale(int(r["id"]), r["name"], r["city"], float(r["amount"]), int(r["qty"]), r["date"], r["note"]) for r in csv.DictReader(f)]
cents = sum(math.floor(s.amount * 100 + 0.5) for s in sales)
print(len(sales), cents, sum(s.qty for s in sales))
