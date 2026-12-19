#!/usr/bin/env python3
"""Ints wrap on a GPU, so `unchecked` (spec/numbers.md) changes nothing there: every shader program of the repository,
with all function bodies in `unchecked { }`, gives the same code but for the braces of a block.
Usage: unchecked.py FLEDGE DIR    DIR is an empty folder; prints FAIL lines and exits 1 on a difference"""
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

fledge, tmp = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def inside(src):
    """The bodies of all functions but main in a block; also one that only a `return` ends."""
    out, body = [], False
    for line in src.split("\n"):
        if body and line == "}":
            out.append("\t}")
            body = False
        out.append(line)
        if re.match(r"(@\w+(\(.*?\))? )*fn .*\{$", line) and not line.startswith("fn main()"):
            out.append("\tunchecked {")
            body = True
    return "\n".join(out)


def code(name, src, target, cwd):
    path, out = os.path.join(tmp, name + ".fdg"), os.path.join(tmp, f"{name}.{target}")
    with open(path, "w") as f:
        f.write(src)
    r = subprocess.run([fledge, "shader", "--target", target, path, "-o", out], capture_output=True, text=True, cwd=cwd)
    if r.returncode:
        return None, (r.stdout + r.stderr)[:300]
    with open(out, "rb") as f:
        return f.read(), ""


def lines(b):
    """Without the lines that are only a brace, and without the blanks at the start of a line. Made names have a place
    in the source or a running number in them: here they are numbered as they come."""
    seen = {}
    text = re.sub(r"\b(once_|_value)(\d+)", lambda m: m[1] + str(seen.setdefault(m[0], len(seen))), b.decode())
    return [x for x in (x.strip() for x in text.split("\n")) if x not in ("{", "}", "")]


def one(job):
    n, path, target = job
    with open(path) as f:
        src = f.read()
    name = f"{n}_{target}"
    plain, _ = code(name + "p", src, target, os.path.dirname(path))
    if plain is None:
        return None  # not for this target, or it uses files of its folder
    with_, why = code(name + "u", inside(src), target, os.path.dirname(path))
    rel = os.path.relpath(path, root)
    if with_ is None:
        return f"FAIL unchecked, {rel}, {target}: {why}"
    if target != "spirv" and lines(plain) != lines(with_):
        d = [f"{a} | {b}" for a, b in zip(lines(plain), lines(with_)) if a != b]
        return f"FAIL unchecked, {rel}, {target}: {(d or ['another number of lines'])[0][:300]}"
    return ""


files = []
for folder in ("tests", "bench", "examples", "experiments"):
    for d, dirs, names in os.walk(os.path.join(root, folder)):
        dirs[:] = sorted(x for x in dirs if x not in ("target", "node_modules"))
        for n in sorted(names):
            p = os.path.join(d, n)
            if n.endswith(".fdg"):
                with open(p, encoding="utf-8", errors="replace") as f:
                    if re.search(r"^@(compute|fragment|vertex)", f.read(), re.M):
                        files.append(p)
jobs = [(i, p, t) for i, p in enumerate(files) for t in ("msl", "wgsl", "spirv", "hlsl", "glsl")]
with ThreadPoolExecutor(4) as pool:
    got = list(pool.map(one, jobs))
bad = [x for x in got if x]
print("\n".join(bad[:20]) if bad else f"unchecked in shaders: {sum(x == '' for x in got)} texts are the same")
sys.exit(bool(bad) or not any(x == "" for x in got))
