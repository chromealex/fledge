import sys


class Bad(Exception):
    pass


def tokens(line):
    out, i = [], 0
    while i < len(line):
        c = line[i]
        if c in " \t":
            i += 1
        elif c.isdigit() and c.isascii():
            j = i
            while j < len(line) and line[j].isdigit() and line[j].isascii():
                j += 1
            if j - i > 12:
                raise Bad()
            out.append(int(line[i:j]))
            i = j
        elif c in "+-*/()":
            out.append(c)
            i += 1
        else:
            raise Bad()
    return out


def evaluate(line):
    ts = tokens(line)
    pos = 0

    def peek():
        return ts[pos] if pos < len(ts) else None

    def expr():
        nonlocal pos
        v = term()
        while peek() in ("+", "-"):
            op = ts[pos]
            pos += 1
            w = term()
            v = v + w if op == "+" else v - w
        return v

    def term():
        nonlocal pos
        v = unary()
        while peek() in ("*", "/"):
            op = ts[pos]
            pos += 1
            w = unary()
            if op == "*":
                v = v * w
            else:
                if w == 0:
                    raise Bad()
                q = abs(v) // abs(w)
                v = q if (v < 0) == (w < 0) else -q
        return v

    def unary():
        nonlocal pos
        t = peek()
        if t == "-":
            pos += 1
            return -unary()
        if t == "(":
            pos += 1
            v = expr()
            if peek() != ")":
                raise Bad()
            pos += 1
            return v
        if isinstance(t, int):
            pos += 1
            return t
        raise Bad()

    v = expr()
    if pos != len(ts):
        raise Bad()
    return v


for line in sys.stdin.read().split("\n"):
    line = line.rstrip("\r")
    if line.strip(" \t") == "":
        continue
    try:
        print(evaluate(line))
    except Bad:
        print("error")
