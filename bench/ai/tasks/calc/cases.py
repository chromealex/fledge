import random


def visible():
    return [("1 + 2 * 3\n(1+2)*3\n-7 / 2\n\n4 / (2 - 2)\n2 +\n", [])]


def expr(r, depth):
    if depth == 0 or r.random() < 0.3:
        s = str(r.randint(0, 999))
        return ("-" + s) if r.random() < 0.15 else s
    op = r.choice("+-*/+-")
    a, b = expr(r, depth - 1), expr(r, depth - 1)
    sp = r.choice(["", " ", "  ", "\t"])
    s = f"{a}{sp}{op}{sp}{b}"
    return f"({s})" if r.random() < 0.5 else s


class Big(Exception):
    pass


class C(int):
    """an int that stops when a step of the reference goes beyond 2**62"""
    def _c(self, v):
        if abs(v) > 2 ** 62:
            raise Big()
        return C(v)

    def __add__(self, o): return self._c(int(self) + int(o))
    def __sub__(self, o): return self._c(int(self) - int(o))
    def __mul__(self, o): return self._c(int(self) * int(o))
    def __floordiv__(self, o): return self._c(int(self) // int(o))
    def __neg__(self): return self._c(-int(self))
    def __abs__(self): return self._c(abs(int(self)))


def fits(line):
    import os
    src = open(os.path.join(os.path.dirname(__file__), "ref", "main.py")).read().split("\nfor line in")[0]
    g = {"int": C, "__name__": "ref"}
    exec(src, g)
    try:
        g["evaluate"](line)
    except Big:
        return False
    except Exception:
        pass
    return True


def hidden():
    r = random.Random(2)
    fixed = ["7", "  42  ", "0", "999999999999", "999999999999 * 999999", "-999999999999*9000000",
             "10 - 4 - 3", "100 / 10 / 5", "2 * 3 + 4 * 5", "-(2 + 3) * 4", "--5", "- - 5", "-7/-2", "7/-2", "-8 / 2",
             "(((1)))", "((2)", "(2))", "2 3", "", "\t", "+5", "5 +", "* 5", "1 ++ 2", "1 + -2", "1 - -2", "3 * -2",
             "abc", "1.5 + 2", "2 ^ 3", "1000000000000", "()", "(1 + 2) (3)", "8 / (4 - 2 * 2)", "0 / 5", "5 % 2",
             "12 / 5 * 5 + 12 - 12 / 5 * 5", "-(-(-(1)))"]
    lines = fixed + [e for e in (expr(r, r.randint(1, 5)) for _ in range(400)) if fits(e)][:300]
    out = [("\n".join(lines) + "\n", [])]
    out.append(("1+2", []))
    out.append(("\n".join([e for e in (expr(r, 7) for _ in range(600)) if fits(e)][:200]) + "\n", []))
    return out
