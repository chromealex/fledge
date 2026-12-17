# Parses 10 MB of JSON into values; prints the number of users, the sum of their ages and the number of tags.
import json, sys

with open(sys.argv[1] + "/data.json", encoding="utf-8") as f:
    users = json.load(f)
print(len(users), sum(u["age"] for u in users), sum(len(u["tags"]) for u in users))
