# Sorts a million people by score, then by name.
class Person:
    __slots__ = ("id", "score", "name")

    def __init__(self, id, score, name):
        self.id, self.score, self.name = id, score, name


def check(people):
    h = 0
    for p in people:
        h = (h * 31 + p.id) % 1000000007
    return h


people = []
x = 42
for i in range(1000000):
    x = (x * 1103515245 + 12345) % 2147483648
    people.append(Person(i, x // 1024 % 100000, "user" + str(x % 900000)))
people.sort(key=lambda p: -p.score)
print(check(people))
people.sort(key=lambda p: p.name)
print(check(people))
