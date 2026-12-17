"""Writes data.json: about 10 MB, an array of 32,000 user records (the same bytes every time)."""
import json, random, sys

rnd = random.Random(7)
WORDS = "alpha beta gamma delta tea jam river stone cloud quiet bright north amber cedar maple Zürich naïve".split()
users = []
for i in range(32000):
    users.append({
        "id": 1000000 + i,
        "name": rnd.choice(WORDS).capitalize() + " " + rnd.choice(WORDS).capitalize(),
        "email": f"user{i}@example.com",
        "age": rnd.randint(18, 90),
        "score": round(rnd.uniform(0, 100), 3),
        "active": rnd.random() < 0.7,
        "tags": [rnd.choice(WORDS) for _ in range(rnd.randint(0, 5))],
        "address": {"city": rnd.choice(WORDS).capitalize(), "zip": f"{rnd.randint(10000, 99999)}", "line": "Street \"%d\"\\n" % rnd.randint(1, 999)},
        "note": None if rnd.random() < 0.5 else " ".join(rnd.choice(WORDS) for _ in range(rnd.randint(5, 25))),
    })
out = sys.argv[1] if len(sys.argv) > 1 else "data.json"
with open(out, "w") as f:
    json.dump(users, f, indent=1, ensure_ascii=False)
