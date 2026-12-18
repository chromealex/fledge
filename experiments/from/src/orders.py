"""Order report: parses orders from text, validates them, and prints totals per customer and product."""
from dataclasses import dataclass, field
from typing import Optional

DATA = """\
# id, customer, product, quantity, unit price in cents
1001, alice, keyboard, 2, 4599
1002, bob, mouse, 1, 1999
1003, alice, monitor, 1, 18900
1004, carol, mouse, 3, 1999
1005, bob, cable, x, 499
1006, dave, keyboard, 1, 4599
1007, carol, , 2, 999
1008, alice, cable, 4, 499
1009, erin, monitor, 2, 18900
1010, bob, keyboard, 1, 4599
"""

DISCOUNTS = {"alice": 10, "erin": 5}


class OrderError(Exception):
    pass


@dataclass
class Order:
    id: int
    customer: str
    product: str
    quantity: int
    price: int

    def total(self) -> int:
        return self.quantity * self.price


@dataclass
class Customer:
    name: str
    orders: list = field(default_factory=list)

    def spent(self) -> int:
        return sum(o.total() for o in self.orders)


def parse_line(line: str) -> Order:
    parts = [p.strip() for p in line.split(",")]
    if len(parts) != 5:
        raise OrderError(f"expected 5 fields, got {len(parts)}")
    oid, customer, product, qty, price = parts
    if not product:
        raise OrderError(f"order {oid}: no product")
    if not qty.isdigit():
        raise OrderError(f"order {oid}: bad quantity '{qty}'")
    return Order(int(oid), customer, product, int(qty), int(price))


def money(cents: int) -> str:
    return f"{cents // 100}.{cents % 100:02d}"


def discount_for(name: str) -> Optional[int]:
    return DISCOUNTS.get(name)


def main():
    customers: dict[str, Customer] = {}
    errors = []
    for line in DATA.splitlines():
        if not line or line.startswith("#"):
            continue
        try:
            order = parse_line(line)
        except OrderError as e:
            errors.append(str(e))
            continue
        customers.setdefault(order.customer, Customer(order.customer)).orders.append(order)

    print("errors:")
    for e in errors:
        print("  " + e)

    per_product = {}
    for c in customers.values():
        for o in c.orders:
            per_product[o.product] = per_product.get(o.product, 0) + o.quantity

    print("customers by spending:")
    ranked = sorted(customers.values(), key=lambda c: c.spent(), reverse=True)
    grand = 0
    for i, c in enumerate(ranked, 1):
        spent = c.spent()
        d = discount_for(c.name)
        if d is not None:
            spent = spent - spent * d // 100
        grand += spent
        note = f" (-{d}%)" if d else ""
        print(f"  {i}. {c.name}: {money(spent)}{note}, {len(c.orders)} orders")

    print("products:")
    for name, qty in sorted(per_product.items()):
        print(f"  {name}: {qty}")
    big = [o.id for c in customers.values() for o in c.orders if o.total() > 10000]
    print("big orders: " + ", ".join(str(x) for x in sorted(big)))
    print("total: " + money(grand))


if __name__ == "__main__":
    main()
