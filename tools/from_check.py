#!/usr/bin/env python3
"""Checks the pages spec/from/*.md against the compiler, so they cannot rot.

  python3 tools/from_check.py FLEDGE [PAGE.md ...]

- Every code span in a table column headed `Fledge` must compile; a lone word or operator is skipped. A cell's spans are tried together
  (one per line), else each alone, in the contexts of bodies(): inside a function where the names of ITEMS
  and LOCALS exist, as an expression, as a type, or as top-level items; util.fdg exists for `use util`.
- In a table with a `fix` column, the first column is a habit from the other language: it must NOT
  compile in any context; `yes` means `fledge fix` turns it into code that compiles in some context,
  `no` means it does not in any.
- A fenced block that starts with ```fledge is a whole program: `fledge run` must succeed, and when the
  block is followed by a fenced block that starts with ```output, the output must be that.
`...` in a span stands for code that is left out.
"""
import os
import re
import subprocess
import sys
import tempfile

# names a span may use: they exist in every context
ITEMS = """struct Point {
	x: f64
	y: f64
}
enum Shape { Circle(f64), Rect(f64, f64) }
fn parse(t: str) -> int! {
	if !is_int(t) {
		fail("not a number: " + t)
	}
	return int(t)
}
fn lookup(k: str) -> int? {
	if k == "a" {
		return 1
	}
	return none
}
fn work(k: int) -> int {
	return k * 2
}
fn show(k: int) {
	print(k)
}
"""
LOCALS = """	var n = 3
	var k = 2
	var x = 1.5
	var y: f32 = 2.5
	var s = "a,b"
	var name = "Ann"
	var ok = true
	var xs = [3, 1, 2]
	var words = ["b", "a"]
	var m = {"a": 1}
	var p = Point { x: 1.0, y: 2.0 }
	var ps = [p]
	var o: int? = 5
	var big: long = 5
	var path = "/tmp/fledge_from_check.txt"
	var mu = mutex(0)
"""
UTIL = "fn add(a: int, b: int) -> int {\n\treturn a + b\n}\n"
ITEM = re.compile(r"^(fn|struct|value struct|enum|const) ")


def bodies(code):
    # `use` lines go to the top of the file
    uses = "".join(l + "\n" for l in code.split("\n") if l.startswith("use "))
    code = "\n".join(l for l in code.split("\n") if not l.startswith("use ")) or "let _u = 0"
    return [uses + b for b in _bodies(code)]


def _bodies(code):
    ind = "\n".join("\t\t\t" + l for l in code.split("\n"))
    loop = f"\tfor _i in 0..1 {{\n\t\tif true {{\n{ind}\n\t\t}}\n\t}}\n"
    expr = f"\tfor _i in 0..1 {{\n\t\tif true {{\n\t\t\tlet _v = {code}\n\t\t}}\n\t}}\n"
    out = []
    for ret, end in (("-> int!", "\treturn 0\n"), ("-> int?", "\treturn 0\n"), ("", "")):
        for b in (loop, expr):
            out.append(f"{ITEMS}fn _t() {ret} {{\n{LOCALS}{b}{end}}}\nfn main() {{\n}}\n")
    out.append(f"{ITEMS}fn _t(_v: {code}) {{\n}}\nfn main() {{\n}}\n")
    out.append(f"{ITEMS}fn _t() -> {code} {{\n\tfail(\"x\")\n}}\nfn main() {{\n}}\n")
    # items first, then the statements in a function
    items = [l for l in code.split("\n") if ITEM.match(l)]
    rest = [l for l in code.split("\n") if not ITEM.match(l)]
    if items and rest:
        body = "".join("\t" + l + "\n" for l in rest)
        out.append("\n".join(items) + f"\n{ITEMS}fn _t() -> int! {{\n{LOCALS}{body}\treturn 0\n}}\nfn main() {{\n}}\n")
    main = "" if re.search(r"^fn main\(", code, re.M) else "fn main() {\n}\n"
    out.append(f"{code}\n{main}")
    if not re.search(r"^(struct Point|enum Shape|fn (parse|lookup|work|show))\b", code, re.M):
        out.append(f"{code}\n{ITEMS}{main}")
    return out


class Checker:
    def __init__(self, fledge):
        self.fledge = fledge
        self.dir = tempfile.mkdtemp()
        self.file = os.path.join(self.dir, "a.fdg")
        with open(os.path.join(self.dir, "util.fdg"), "w") as f:
            f.write(UTIL)

    def run(self, cmd, src):
        with open(self.file, "w") as f:
            f.write(src)
        r = subprocess.run([self.fledge, cmd, self.file], capture_output=True, text=True)
        return r.returncode == 0, r.stdout + r.stderr

    def compiles(self, code):
        return any(self.run("check", b)[0] for b in bodies(code))

    def fixes(self, code):
        """whether `fledge fix` makes the code compile in some context"""
        for b in bodies(code):
            if self.run("fix", b)[0]:
                return True
        return False


def spans(cell):
    return [m.group(2).strip() for m in re.finditer(r"(`+)(.+?)\1", cell)]


def cells(line):
    parts = re.split(r"(?<!\\)\|", line.strip())[1:-1]
    return [p.replace("\\|", "|").strip() for p in parts]


def check_page(ck, path):
    errs = []
    lines = open(path, encoding="utf-8").read().split("\n")
    head = None
    n = 0
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("```fledge"):
            j = i + 1
            while not lines[j].startswith("```"):
                j += 1
            prog = "\n".join(lines[i + 1:j]) + "\n"
            want = None
            if j + 1 < len(lines) and lines[j + 1].startswith("```output"):
                k = j + 2
                while not lines[k].startswith("```"):
                    k += 1
                want = "\n".join(lines[j + 2:k]) + "\n"
            ok, out = ck.run("run", prog)
            n += 1
            if not ok:
                errs.append(f"{path}:{i + 1}: program fails: {out[:400]}")
            elif want is not None and out != want:
                errs.append(f"{path}:{i + 1}: output differs:\n{out}")
            i = j + 1
            continue
        if not line.startswith("|"):
            head = None
            i += 1
            continue
        row = cells(line)
        if head is None:
            head = [c.lower() for c in row]
            i += 2  # skip |---|
            continue
        for col, h in enumerate(head):
            if col >= len(row):
                continue
            # a lone word or operator names a thing; it is no code
            code = [c.replace("...", "") for c in spans(row[col]) if not re.fullmatch(r"[A-Za-z_]+|[^\w\s\"']+", c)]
            if h == "fledge" and code:
                n += 1
                if not ck.compiles("\n".join(code)) and not all(ck.compiles(c) for c in code):
                    errs.append(f"{path}:{i + 1}: does not compile: {row[col]}")
        if "fix" in head:
            claim = row[head.index("fix")].lower()
            for habit in spans(row[0]):
                n += 1
                if ck.compiles(habit):
                    errs.append(f"{path}:{i + 1}: the habit `{habit}` compiles in Fledge")
                    continue
                fixed = ck.fixes(habit)
                if claim.startswith("yes") and not fixed:
                    errs.append(f"{path}:{i + 1}: `fledge fix` does not repair `{habit}`, but the page says yes")
                if claim.startswith("no") and fixed:
                    errs.append(f"{path}:{i + 1}: `fledge fix` now repairs `{habit}`: change `no` to `yes`")
        i += 1
    return n, errs


def main():
    ck = Checker(os.path.abspath(sys.argv[1]))
    pages = sys.argv[2:] or sorted(
        os.path.join("spec/from", f) for f in os.listdir("spec/from") if f.endswith(".md"))
    total, bad = 0, []
    for p in pages:
        n, errs = check_page(ck, p)
        total += n
        bad += errs
        print(f"{p}: {n} checks, {len(errs)} failed")
    for e in bad:
        print("FAIL " + e)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
