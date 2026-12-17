# Reads 10 MB of JSON into dataclasses; prints the number of users, the sum of their ages and the number of tags.
import json, sys
from dataclasses import dataclass


@dataclass
class Address:
    city: str
    zip: str
    line: str


@dataclass
class User:
    id: int
    name: str
    email: str
    age: int
    score: float
    active: bool
    tags: list
    address: Address
    note: str | None


def user(d):
    d["address"] = Address(**d["address"])
    return User(**d)


with open(sys.argv[1] + "/data.json", encoding="utf-8") as f:
    users = [user(d) for d in json.load(f)]
print(len(users), sum(u.age for u in users), sum(len(u.tags) for u in users))
