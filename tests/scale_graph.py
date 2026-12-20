"""Exercise a cyclic import graph through the checker, backends and build cache."""
import json
from pathlib import Path
import subprocess
import sys

fledge = sys.argv[1]
# Two functions per module puts the checker above the parallel threshold.
N = 151


def run(*args, fails=False):
    p = subprocess.run(args, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=90)
    if (p.returncode != 0) != fails:
        raise RuntimeError(f"{args} returned {p.returncode}: {p.stdout[:700]}")
    return p.stdout


def source(name, text):
    Path(name + ".fdg").write_text(text, encoding="utf-8")


# Every edge has a reverse, every pair of neighbours forms a diamond with
# core, and every module gives the same function names a different meaning.
for i in range(N):
    source(f"unit{i}", f"""use unit{(i + 1) % N} as after
use unit{(i - 1) % N} as before
use core as common

fn value() -> int {{
    return common.pick({i}, {2 * i + 1})
}}

fn walk(depth: int) -> int {{
    if depth==0 {{
        return value()
    }}
    return before.value()+after.walk(depth-1)
}}
""")
source("main", f"""use unit0 as first
use unit{N-1} as last
use core

fn main() {{
    print(first.walk({N - 1})+last.value())
    print(core.pick("a", "b"))
}}
""")

# Independent oracle. The walk visits the predecessor of each of the
# first N-1 units, then the last unit. main adds the last one once more.
indices = [(i - 1) % N for i in range(N - 1)] + [N - 1, N - 1]
exe = str(Path("graph.exe" if sys.platform == "win32" else "graph").resolve())


def verify(which):
    source("core", f"fn pick[T](a: T, b: T) -> T {{\n    return {which}\n}}\n")
    total = sum(i if which == "a" else 2 * i + 1 for i in indices)
    expected = f"{total}\n{which}\n"
    results = [run(fledge, "run", *mode, "main.fdg") for mode in ([], ["--interpret"])]
    for mode in ([], ["--release"]):
        run(fledge, "build", *mode, "main.fdg", "-o", exe)
        results.append(run(exe))
    if results != [expected] * 4:
        raise AssertionError((expected, results))


verify("a")
verify("b")  # edit one shared generic instance source, keep the same cache

# An error in the shared dependency must be reported once, not once per
# path to it. Rechecking and a cached build must both see the edit.
source("core", "fn pick[T](a: T, b: T) -> T {\n    return missing\n}\n")
for command in (["check"], ["check"], ["build", "--release"]):
    out = run(fledge, *command, "main.fdg", fails=True)
    errors = json.loads(out)["errors"]
    if len(errors) != 1 or errors[0].get("file") != "core.fdg" or "missing" not in errors[0]["message"]:
        raise AssertionError(out[:700])
verify("a")
print("cyclic imports and shared generics ok")
