"""Writes data.json into the folder given: about 10 MB, an array of 32,000 user records, the same on every run."""
import json, os, random, sys

rnd = random.Random(7)
WORDS = "alpha beta gamma delta tea jam river stone cloud quiet bright north amber cedar maple Zürich naïve".split()
users = []
for i in range(32000):
    score = rnd.randint(0, 99999)
    users.append({
        "id": 1000000 + i,
        "name": rnd.choice(WORDS).capitalize() + " " + rnd.choice(WORDS).capitalize(),
        "email": f"user{i}@example.com",
        "age": rnd.randint(18, 90),
        "score": (score + (score % 10 == 0)) / 1000,  # three decimals, which every language prints the same
        "active": rnd.random() < 0.7,
        "tags": [rnd.choice(WORDS) for _ in range(rnd.randint(0, 5))],
        "address": {"city": rnd.choice(WORDS).capitalize(), "zip": f"{rnd.randint(10000, 99999)}", "line": "Street \"%d\"\\n" % rnd.randint(1, 999)},
        "note": None if rnd.random() < 0.5 else " ".join(rnd.choice(WORDS) for _ in range(rnd.randint(5, 25))),
    })
with open(os.path.join(sys.argv[1], "data.json"), "w") as f:
    json.dump(users, f, indent=1, ensure_ascii=False)
