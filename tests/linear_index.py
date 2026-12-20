"""Differential test for i*n+j in Cranelift. Pass a compiler path and an optional number of random cases."""
from pathlib import Path
import random
import re
import subprocess
import sys
import tempfile

MAX = 2**31 - 1
MIN = -2**31
EDGE = (MIN, MIN + 1, -46341, -46340, -1, 0, 1, 2, 46339, 46340, 46341, 65536, MAX - 1, MAX)
MODES = ("square", "loop", "array", "length", "changed", "branch", "inner", "late", "different", "negative", "wide")


def function(mode):
    # Every function keeps its own control flow. A skipped square or an assignment in any arm is enough
    # to invalidate a proof. Early exits let the test reach large coordinates without allocating a matrix.
    setup = "let area = n*n\nprint(area)"
    if mode == "loop":
        setup = "for p in 0..n*n { break }"
    if mode == "array":
        setup = "let a = array(n*n, 1)"
    if mode == "length":
        setup = "let a = [1]\n" + setup
    if mode == "branch":
        setup = "if row<0 { print(n*n) }"
    if mode == "wide":
        setup = "print(long(n)*long(n))"
    if mode == "changed":
        setup += "\nif row>=0 { n = other }"
    value = "a[i*n+j]" if mode in ("array", "length") else "i*n+j"
    return f"""
fn trial_{mode}(start: int, other: int, row: int, col: int) -> int {{
    var n = start
    {setup}
    for i in 0..n {{
        if i!=row {{ continue }}
        for j in {'col' if mode=='negative' else '0'}..{'other' if mode=='different' else 'n'} {{
            if j!=col {{
                {'n = other' if mode=='late' else ''}
                continue
            }}
            {'if col>=0 { n = other }' if mode=='inner' else ''}
            let x = {value}
            return x
        }}
        break
    }}
    return -1
}}
"""


def program():
    calls = "".join(f'if a[0]=="{m}" {{ print(trial_{m}(n, k, row, col)) }}\n' for m in MODES)
    return "".join(map(function, MODES)) + """
fn main() {
    let a = args()
    let n = int(a[1])
    let k = int(a[2])
    let row = int(a[3])
    let col = int(a[4])
""" + calls + "}\n"


def oracle(mode, n, other, row, col):
    out = []
    square = n*n
    if mode != "branch":
        if mode != "wide" and square > MAX:
            return ["FDG1017"]
        if mode not in ("array", "loop"):
            out.append(str(square))
    if mode == "changed":
        n = other
    if row >= n or col >= (other if mode == "different" else n):
        return out + ["-1"]
    if mode == "inner" or (mode == "late" and col > 0):
        n = other
    product = row*n
    value = product + col
    if not (MIN <= product <= MAX and MIN <= value <= MAX):
        return out + ["FDG1017"]
    if mode in ("array", "length"):
        return out + ["1" if value < (square if mode == "array" else 1) else "FDG1001"]
    return out + [str(value)]


def cases(count):
    for n in EDGE:
        yield ("square", n, 0, max(0, min(46339, n-1)), max(0, min(46339, n-1)))
    for mode in MODES:
        yield (mode, 3, 5, 2, 2)
    for mode in ("branch", "wide"):
        yield (mode, MAX, 2, 1, 1)  # addition
        yield (mode, MAX, 2, 2, 0)  # multiplication
    yield ("array", 46341, 0, 0, 0)
    yield ("loop", 46341, 1, 0, 0)
    yield ("late", 4, MAX, 1, 1)
    yield ("inner", 4, MIN, 2, 0)
    yield ("changed", 1, MAX, 1, 1)
    yield ("negative", 46340, 1, 1, MIN)
    yield ("length", 46340, 0, 46339, 46339)
    rng = random.Random(0x1D3)
    for _ in range(count):
        mode = rng.choice(MODES)
        n = rng.choice(EDGE + (rng.randint(2, 46340),))
        if mode == "array":
            n = rng.randrange(100)
        row = rng.randrange(0, min(46340, max(n, 4)))
        col = rng.randrange(0, min(46340, max(n, 4)))
        if mode == "negative":
            col = rng.randint(MIN, -1)
        yield mode, n, rng.choice(EDGE), row, col


def execute(command, args):
    p = subprocess.run([*command, *map(str, args)], capture_output=True, text=True, timeout=15)
    out = p.stdout.splitlines()
    if p.returncode:
        if not (p.stderr or out):
            raise ValueError(f"{command} {args} exited {p.returncode} with no error")
        # Keep the location too. An earlier trap must report a different line.
        err = p.stderr or out.pop()
        code = re.search(r'"code":"(FDG10\d\d)"', err)
        line = re.search(r'"at":"(\d+)"', err)
        if not (code and line):
            raise ValueError(f"{command} {args} failed: {p.stdout} {p.stderr}")
        return out + [code[1]], line[1]
    return out, None


def main():
    compiler = Path(sys.argv[1]).resolve()
    trials = list(cases(int(sys.argv[2]) if len(sys.argv)>2 else 8))
    with tempfile.TemporaryDirectory() as d:
        src = Path(d)/"index.fdg"
        src.write_text(program())
        subprocess.run([compiler, "fmt", src], check=True)
        cmds = [[compiler, "run", "--interpret", src], [compiler, "run", src]]
        for mode, flags in (("fast", []), ("release", ["--release"])):
            exe = Path(d)/mode
            subprocess.run([compiler, "build", *flags, src, "-o", exe], check=True)
            cmds.append([exe])
        for args in trials:
            want = oracle(*args)
            reference = execute(cmds[0], args)
            if reference[0] != want:
                raise ValueError(f"VM {args}: {reference}, expected {want}")
            for cmd in cmds[1:]:
                result = execute(cmd, args)
                if result != reference:
                    raise ValueError(f"{cmd} {args}: {result}, expected {reference}")
    print(f"linear indices: {len(trials)} cases passed in four modes")


if __name__ == "__main__":
    main()
