#!/usr/bin/env python3
"""Rattle (github.com/anthropics/rattle, Apache-2.0, research preview) beside our tables: tokens, lines and mistakes
found at compile time. No run times: it runs only on x86-64 Linux, which is emulated on the Mac of our tables.

  python3 bench/rattle/bench.py tokens      tokens and lines of every program
  python3 bench/rattle/bench.py control     the same files with rustc on this machine: writes expected.json and
                                            control.json (what rustc says about the mistakes; NOT Rattle's answer)
  python3 bench/rattle/bench.py pack DIR    what vm/guest/programs.py takes
  python3 bench/rattle/bench.py report      the tables, from results.json; without it nothing counts as compiled

Needs gpt-tokenizer as bench/tokens.cjs does (NODE_PATH works too).
"""
import hashlib, json, os, re, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, HERE)
from mutations import M

COMMIT = "3237c1496bb7566637d2bacf51c67d8c984d4e56"
SMALL = ["collatz", "fib", "matmul", "nbody", "pipeline", "sieve", "sort", "text", "trees", "words"]
THREADS = ["psum_std", "pmap_std", "ptree_std", "pipe_mpsc"]
BUILD_FILE = """load("@rattle//bazel:rules.bzl", "rattle_binary")

rattle_binary(
    name = "{}",
    deps = ["@rattle//library/std"],
)
"""


def path(name):
    """The dialect takes ordinary Rust in a .rs file, so a program is the Rust one of our tables, unless Rattle needs
    another text: then it lies here as NAME.rs."""
    own = os.path.join(HERE, name + ".rs")
    if os.path.exists(own):
        return own
    if name in THREADS:
        return os.path.join(ROOT, "bench", "threads", "rust", "src", "bin", name + ".rs")
    return os.path.join(ROOT, "bench", name, name + ".rs")


def count(file, raw=False):
    r = subprocess.run(["node", os.path.join(ROOT, "bench", "tokens.cjs"), *(["--raw"] if raw else []), file],
                       capture_output=True, text=True)
    if r.returncode:
        sys.exit(r.stderr)
    return tuple(int(n) for n in r.stdout.split()[-2:])


def count_text(text, ext="txt", raw=True):
    with tempfile.NamedTemporaryFile("w", suffix="." + ext) as f:
        f.write(text)
        f.flush()
        return count(f.name, raw)


def load(name):
    p = os.path.join(HERE, name)
    return json.load(open(p)) if os.path.exists(p) else None


def accepted(name, res):
    """compiled by Rattle, with the right output, and the file has not changed since"""
    row = res and res["programs"].get(name)
    return bool(row and row["accepted"]
                and row["source_sha256"] == hashlib.sha256(open(path(name), "rb").read()).hexdigest())


def mutate(src, pairs):
    """the new source and the lines (1-based) that the change touched (as bench/zero/repair/repair.py)"""
    lines = set()
    for old, new in pairs:
        assert src.count(old) == 1, old
        i = src.index(old)
        first = src[:i].count("\n") + 1
        src = src[:i] + new + src[i + len(old):]
        lines |= set(range(first, first + new.count("\n") + 1))
    return src, lines


def right_line(src, line, lines, at):
    if line is None:
        return False
    text = src.split("\n")[line - 1] if 0 < line <= src.count("\n") + 1 else ""
    return line in lines or bool(at) and at in text


def tokens():
    res = load("results.json")
    print(f"| | tokens | lines | build file, tokens | Rattle {COMMIT[:8]} |\n|---|---:|---:|---:|---|")
    total = [0, 0]
    for name in SMALL + THREADS + ["logstat"]:
        t, l = count(path(name))
        if name in SMALL:
            total = [total[0] + t, total[1] + l]
        b = count_text(BUILD_FILE.format(name).strip())[0]
        state = "accepted, output right" if accepted(name, res) else "not checked by Rattle's compiler yet"
        print(f"| {name} | {t} | {l} | {b} | {state} |")
    print(f"| **total of the ten in bench/README.md** | {total[0]} | {total[1]} | | |")
    base = os.path.join(HERE, "proved", "fib")
    parts = []
    for rel in ("src/main.rt", "specs/Lib.antt", "proofs/Invariants.antt", "proofs/Lib.antt"):
        text = "\n".join(x for x in open(os.path.join(base, rel)).read().split("\n") if x.strip() and not x.startswith("--"))
        t, l = count_text(text, "rt" if rel.endswith(".rt") else "txt", raw=not rel.endswith(".rt"))
        parts.append(f"{rel} {t} / {l}")
    print("\nproved/fib (a draft with an open proof, not checked by Rattle's compiler yet), tokens / lines: " + ", ".join(parts))


def rustc(src, folder, name):
    file = name + ".rs"
    open(os.path.join(folder, file), "w").write(src)
    # overflow checks, as Rattle's dialect has them
    r = subprocess.run(["rustc", "--edition", "2024", "-O", "-C", "overflow-checks=on", file], cwd=folder,
                       capture_output=True, text=True)
    if r.returncode:
        return None, r.stderr
    q = subprocess.run([os.path.join(folder, name)], capture_output=True, text=True, timeout=600)
    return q, r.stderr


def control():
    folder = tempfile.mkdtemp(prefix="rattle-control-")
    expected, rows = {}, []
    for name in SMALL + THREADS + ["logstat"]:
        q, err = rustc(open(path(name)).read(), folder, name)
        assert q and q.returncode == 0, (name, err, q)
        expected[name] = q.stdout
        print(name, "ok", flush=True)
    json.dump(expected, open(os.path.join(HERE, "expected.json"), "w"), indent=1)
    src = open(path("logstat")).read()
    for m in M:
        if not m["rs"]:
            continue
        new, lines = mutate(src, m["rs"])
        q, err = rustc(new, folder, "logstat")
        line = re.search(r"^error.*?--> logstat.rs:(\d+)", err, re.S | re.M) if q is None else None
        kind = "compile error" if q is None else "run-time error" if q.returncode else \
            "no effect" if q.stdout == expected["logstat"] else "wrong output"
        rows.append({"id": m["id"], "rustc": kind,
                     "line_ok": right_line(new, int(line.group(1)) if line else None, lines, m["at"]) if q is None else None,
                     "tokens": count_text(err)[0] if q is None else None})
        print(rows[-1], flush=True)
    json.dump(rows, open(os.path.join(HERE, "control.json"), "w"), indent=1)
    shutil.rmtree(folder)


def pack(out):
    expected = load("expected.json")
    src = open(path("logstat")).read()
    os.makedirs(out, exist_ok=True)
    json.dump({"rattle_commit": COMMIT,
               "programs": [{"name": n, "file": n + ".rs", "source": open(path(n)).read(), "expected": expected[n],
                             "build_file": BUILD_FILE.format(n)} for n in SMALL + THREADS + ["logstat"]],
               "mistakes": [{"id": m["id"], "source": mutate(src, m["rs"])[0]} for m in M if m["rs"]]},
              open(os.path.join(out, "pack.json"), "w"), indent=1)


def report():
    res = load("results.json")
    if not res:
        sys.exit("no results.json: Rattle's compiler has not run yet, so there is nothing to report (try `tokens`)")
    print(f"compiler {res['compiler_sha256'][:16]}, commit {res['rattle_commit'][:8]}\n")
    tokens()
    right, src = load("expected.json")["logstat"], open(path("logstat")).read()
    print("\n| mistake | kind | Rattle | right line | tokens |\n|---|---|---|---|---:|")
    found = points = n = 0
    sizes = []
    for m in M:
        row = res["mistakes"].get(m["id"])
        if not m["rs"]:
            print(f"| {m['id']} | {m['kind']} | not a mistake here: {m['why']} | | |")
            continue
        new, lines = mutate(src, m["rs"])
        n += 1
        if not row["compiled"]:
            at = re.search(r"--> logstat\.rs:(\d+)", row["messages"])
            kind, t = "compile error", count_text(row["messages"])[0]
            ok = right_line(new, int(at.group(1)) if at else None, lines, m["at"])
            if not at:
                kind = "compile error without a place: CHECK BY HAND"
            found, sizes = found + 1, sizes + [t]
        else:
            t = None
            kind = f"run-time error ({row['run_status']})" if row["run_status"] != "ok" else \
                "no effect" if row["stdout"] == right else "wrong output"
            ok = False  # a panic's place is read by hand from row["stderr"]
        points += ok
        print(f"| {m['id']} | {m['kind']} | {kind} | {'yes' if ok else 'no'} | {t if t else '–'} |")
    sizes.sort()
    median = sizes[len(sizes) // 2] if len(sizes) % 2 else (sizes[len(sizes) // 2 - 1] + sizes[len(sizes) // 2]) / 2
    print(f"\nfound by the compiler: {found} of {n}; first message at the right line: {points}; "
          f"tokens per message: median {median}, mean {sum(sizes) / len(sizes):.0f}")


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd == "pack" and len(sys.argv) == 3:
        pack(sys.argv[2])
    elif cmd in ("tokens", "control", "report"):
        globals()[cmd]()
    else:
        sys.exit(__doc__)
