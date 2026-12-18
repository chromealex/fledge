# Reads 10 MB of JSON into dataclasses and writes them back as compact JSON; prints its size in bytes.
import json, sys
from dataclasses import asdict, dataclass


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
text = json.dumps([asdict(u) for u in users], separators=(",", ":"), ensure_ascii=False)
print(len(text.encode()))
