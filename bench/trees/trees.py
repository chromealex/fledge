# Builds and walks many binary trees (the "binary trees" benchmark).
class Tree:
    __slots__ = ("kids",)

    def __init__(self, kids):
        self.kids = kids


def build(depth):
    if depth == 0:
        return Tree([])
    return Tree([build(depth - 1), build(depth - 1)])


def size(t):
    if not t.kids:
        return 1
    return 1 + size(t.kids[0]) + size(t.kids[1])


top = 16
long_lived = build(top)
depth = 4
while depth <= top:
    rounds = 1 << (top - depth + 4)
    total = 0
    for i in range(rounds):
        total += size(build(depth))
    print(f"{rounds} trees of depth {depth}: {total}")
    depth += 4
print(size(long_lived))
