#!/usr/bin/env python3
"""Makes a failing program of the differential fuzzer small: removes lines and whole blocks while the program
still compiles and the same modes still differ (or crash).

    reduce.py FILE [--modes jit,release] [--fledge PATH]   prints the smaller program
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import clock  # noqa: E402


def blocks(lines):
    """(start, end) of every line range that can go: a line, or a line ending in `{` with its whole block
    (found by indentation: the code is indented with tabs)."""
    out = []
    ind = lambda l: len(l) - len(l.lstrip("\t"))
    for i, l in enumerate(lines):
        s = l.strip()
        if not s:
            continue
        if s.endswith("{") and not s.startswith("}"):
            for j in range(i + 1, len(lines)):
                t = lines[j].strip()
                if ind(lines[j]) == ind(l) and t.startswith("}") and not t.endswith("{"):
                    out.append((i, j + 1))
                    break
        elif not s.startswith("}"):
            out.append((i, i + 1))
    return out


def keeps(src, runner, modes, want):
    """Whether src still fails the same way: the same modes differ, with the same signature."""
    from run import differs, signature
    res, _ = runner.run(src, sorted(set(["jit"] + [m for m in modes if m not in ("asan", "vmasan", "tsan", "check")])), "asan" in modes or "vmasan" in modes, "tsan" in modes)
    if res is None:
        return False
    bad = differs(res)
    return bad == modes and signature(res, bad) == want


OPS = [" + ", " - ", " * ", " / ", " % ", " & ", " | ", " ^ ", " << ", " >> ", " && ", " || ", " ?? ", " == ", " != ", " < ", " <= ", " > ", " >= "]


def simpler(line):
    """Versions of a line with one `(a op b)` replaced by a or b (both sides have the same type for most ops)."""
    out = []
    stack = []
    for i, ch in enumerate(line):
        if ch == "(":
            stack.append(i)
        elif ch == ")" and stack:
            a = stack.pop()
            inner = line[a + 1:i]
            depth, k = 0, 0
            while k < len(inner):
                c = inner[k]
                if c in "([{":
                    depth += 1
                elif c in ")]}":
                    depth -= 1
                elif c == '"':
                    k = inner.find('"', k + 1)
                    if k < 0:
                        break
                elif c == "," and depth == 0:
                    break  # arguments of a call
                elif depth == 0:
                    for op in OPS:
                        if inner.startswith(op, k):
                            left, right = inner[:k], inner[k + len(op):]
                            out.append(line[:a] + "(" + left + ")" + line[i + 1:])
                            out.append(line[:a] + "(" + right + ")" + line[i + 1:])
                            break
                k += 1
    return out


def reduce(src, runner, modes, budget=1500, sig=None, seconds=None):
    """seconds: the longest time to spend; a program that only runs into timeouts needs minutes for each try."""
    end = clock.active() + seconds if seconds else float("inf")
    if sig is None:
        from run import differs, signature
        res, _ = runner.run(src, sorted(set(["jit"] + [m for m in modes if m not in ("asan", "vmasan", "tsan", "check")])), "asan" in modes or "vmasan" in modes, "tsan" in modes)
        sig = signature(res, differs(res))
    want = sig
    lines = src.split("\n")
    tries = 0
    changed = True
    while changed and tries < budget and clock.active() < end:
        changed = False
        # big blocks first
        cands = sorted(blocks(lines), key=lambda b: b[0] - b[1])
        for (a, b) in cands:
            if tries >= budget or clock.active() >= end:
                break
            if b > len(lines):
                continue
            if lines[a].startswith("fn main()"):
                continue
            new = lines[:a] + lines[b:]
            tries += 1
            if keeps("\n".join(new), runner, modes, want):
                lines = new
                changed = True
                break
    # the rest one line at a time, from the end
    i = len(lines) - 1
    while i >= 0 and tries < budget and clock.active() < end:
        s = lines[i].strip()
        if s and not s.startswith("}") and not s.endswith("{") and not s.startswith("fn main"):
            new = lines[:i] + lines[i + 1:]
            tries += 1
            if keeps("\n".join(new), runner, modes, want):
                lines = new
        i -= 1
    # then expressions: (a op b) to a or b
    i = 0
    while i < len(lines) and tries < budget and clock.active() < end:
        for alt in simpler(lines[i])[:40]:
            if tries >= budget or clock.active() >= end:
                break
            new = lines[:i] + [alt] + lines[i + 1:]
            tries += 1
            if keeps("\n".join(new), runner, modes, want):
                lines = new
                break
        else:
            i += 1
    return "\n".join(lines)


def main():
    import argparse
    import tempfile
    from run import Runner, ROOT, MODES, differs
    clock.start()
    ap = argparse.ArgumentParser()
    ap.add_argument("file")
    ap.add_argument("--modes")
    ap.add_argument("--fledge", default=os.path.join(ROOT, "target", "release", "fledge"))
    args = ap.parse_args()
    r = Runner(os.path.abspath(args.fledge), tempfile.mkdtemp(prefix="dfz-red-"))
    src = open(args.file).read()
    if args.modes:
        modes = args.modes.split(",")
    else:
        res, _ = r.run(src, MODES, True)
        modes = differs(res)
        if not modes:
            sys.exit("the modes agree on this program")
    print(reduce(src, r, modes))


if __name__ == "__main__":
    main()
