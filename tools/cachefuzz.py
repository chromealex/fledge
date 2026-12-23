#!/usr/bin/env python3
"""Random programs with a cache in a struct field: functions that store what they get into a map or an array of
it, evict with `remove`, give values out, and loops that call them with new values, named ones, values changed
afterwards, values kept elsewhere, in tasks and parallel loops. `run --interpret`, which frees nothing of this,
says what is right; compared with it: `run`, `build --release`, and with --asan the C under AddressSanitizer
(the runtime poisons what an arena gives back). Also prints the peak memory of the release program with --peak.

usage: tools/cachefuzz.py --fledge PATH [--count N] [--seed N] [--jobs N] [--out DIR] [--asan] [--rounds N]
"""
import argparse, os, random, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

KINDS = {
    "arr": ("[int]", "[{i}, {i}*2, {i}%7]", "{x}[0]+len({x})", "{x}[0] += 1"),
    "item": ("Item", "Item {{ a: {i}, b: [{i}, 1] }}", "{x}.a+{x}.b[0]", "{x}.a += 1"),
    "dict": ("{str: int}", '{{"a": {i}}}', '{x}["a"]', '{x}["a"] = 7'),
    "text": ("str", '"s"+str({i})', "len({x})", None),
    "nest": ("[[int]]", "[[{i}], [{i}, 2]]", "{x}[1][0]+len({x})", "{x}[0][0] += 1"),
}


def program(r: random.Random, rounds: int) -> str:
    kind = r.choice(list(KINDS))
    ty, make, sumf, mut = KINDS[kind]
    mk = lambda i: make.format(i=i)
    sm = lambda x: sumf.format(x=x)
    K = r.choice([3, 7, 20, 50])
    cap = r.randint(1, K)
    off = r.randint(0, K)
    out = ["use collections", "", "struct Item { a: int, b: [int] }", "",
           f"struct C {{ m: {{int: {ty}}}, xs: [{ty}], n: int }}", ""]
    # the functions of the cache
    out += [f"fn put(c: C, k: int, v: {ty}) {{",
            f"\tif len(c.m)>={cap} {{", f"\t\tremove(c.m, (k+{off})%{K})", "\t}", "\tc.m[k] = v", "\tc.n += 1", "}", ""]
    out += [f"fn put2(c: C, k: int, v: {ty}) {{", "\tput(c, k, v)", "}", ""]
    out += [f"fn slot(c: C, k: int, v: {ty}) {{", "\tc.xs[k%len(c.xs)] = v", "}", ""]
    out += [f"fn either(c: C, k: int, v: {ty}) {{", "\tif k%2==0 {", "\t\tc.m[k] = v", "\t\treturn", "\t}",
            "\tc.xs[k%len(c.xs)] = v", "}", ""]
    out += [f"fn look(c: C, k: int, d: {ty}) -> {ty} {{", "\tif has(c.m, k) {", "\t\treturn c.m[k]", "\t}", "\treturn d", "}", ""]
    out += [f"fn score(x: {ty}) -> int {{", f"\treturn {sm('x')}", "}", ""]
    out += [f"fn work(x: {ty}) -> int {{", f"\treturn {sm('x')}*2", "}", ""]
    # a loop body of random statements
    body = []
    n = r.randint(1, 5)
    uses_lru = r.random() < 0.3
    for s in range(n):
        k = f"(i+{r.randint(0, 9)})%{K}"
        c = r.randint(0, 13)
        if c == 0:
            body.append(f"put(c, {k}, {mk('i')})")
        elif c == 1:
            body.append(f"put2(c, {k}, {mk('i+1')})")
        elif c == 2:
            body.append(f"slot(c, {k}, {mk('i')})")
        elif c == 3:
            body.append(f"either(c, {k}, {mk('i+3')})")
        elif c == 4:
            # a named value: two places if it is read or changed later
            body.append(f"let v{s} = {mk('i')}")
            body.append(f"put(c, {k}, v{s})")
            if mut and r.random() < 0.7:
                body.append(mut.format(x=f"v{s}"))
            body.append(f"t += {sm(f'v{s}')}")
        elif c == 5:
            body.append(f"let v{s} = {mk('i')}")
            body.append(f"put(c, {k}, v{s})")
            body.append(f"push(hist, v{s})")
        elif c == 6:
            # a value given out, kept in older data while the cache evicts it
            body.append(f"push(hist, look(c, {k}, {mk('0')}))")
        elif c == 7:
            # read before and after the store that replaces it, in the same round
            body.append(f"let g{s} = look(c, {k}, {mk('1')})")
            body.append(f"put(c, {k}, {mk('i+5')})")
            body.append(f"t += score(g{s})")
        elif c == 8:
            body.append(f"t += score(look(c, {k}, {mk('2')}))")
        elif c == 9:
            body.append(f"let w{s} = spawn work(look(c, {k}, {mk('3')}))")
            body.append(f"put(c, {k}, {mk('i+7')})")
            body.append(f"t += wait(w{s})")
        elif c == 10:
            body.append(f"if i%{r.randint(2, 9)}==0 {{")
            body.append(f"\tput(c, {k}, {mk('i')})")
            body.append("}")
        elif c == 11:
            body.append(f"hold = look(c, {k}, {mk('4')})")
            body.append(f"put(c, {k}, {mk('i+9')})")
        elif c == 12 and uses_lru:
            body.append(f"put(lr, {k}, {mk('i')})")
            body.append(f"if let lv{s} = get(lr, {k}) {{ t += score(lv{s}) }}")
        else:
            body.append(f"let x{s} = c.xs[{k}%len(c.xs)]")
            body.append(f"slot(c, {k}, {mk('i+2')})")
            body.append(f"t += score(x{s})")
    main = ["fn main() {",
            f"\tlet c = C {{ m: {{}}, xs: array(4, {mk('0')}), n: 0 }}",
            f"\tlet hist: [{ty}] = []",
            f"\tvar hold = {mk('0')}",
            f"\tlet lr = collections.lru[int, {ty}]({cap})",
            "\tvar t = 0",
            f"\tfor i in 0..{rounds} {{"]
    main += ["\t\t" + b for b in body]
    main += ["\t}",
             "\tfor k in keys(c.m) {", f"\t\tt += score(c.m[k])*(k+1)", "\t}",
             "\tfor x in c.xs {", "\t\tt += score(x)", "\t}",
             "\tfor x in hist {", "\t\tt += score(x)", "\t}",
             "\tt += score(hold)+c.n+len(hist)+len(lr)",
             "\tprint(t)", "}"]
    return "\n".join(out + main) + "\n"


def run(cmd, timeout=120, env=None):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, env=env)
        return p.stdout + p.stderr, p.returncode
    except subprocess.TimeoutExpired:
        return "timeout", -1


def one(a, seed):
    r = random.Random(seed)
    src = program(r, a.rounds)
    b = os.path.join(a.out, f"c{seed}")
    with open(b + ".fdg", "w") as f:
        f.write(src)
    want, code = run([a.fledge, "run", "--interpret", b + ".fdg"])
    if '"ok":false' in want and "FDG1" not in want:
        return seed, "does not compile: " + want[:400], True
    bad = []
    got, _ = run([a.fledge, "run", b + ".fdg"])
    if got != want:
        bad.append(f"run: {got[:120]!r} want {want[:120]!r}")
    t, c = run([a.fledge, "build", "--release", b + ".fdg", "-o", b + ".bin", "--emit-c", b + ".c"])
    if c != 0:
        bad.append("build " + t[:300])
    else:
        got, _ = run([b + ".bin"])
        if got != want:
            bad.append(f"release: {got[:120]!r}")
        if a.asan:
            t, c = run(["clang", "-O1", "-g", "-fsanitize=address,undefined", "-fwrapv", "-w", b + ".c", "-o", b + ".asan", "-lm"])
            got, _ = run([b + ".asan"]) if c == 0 else (t, c)
            if got != want:
                bad.append(f"asan: {got[:600]}")
    for x in (".bin", ".asan", ".c"):
        if os.path.exists(b + x):
            os.remove(b + x)
    subprocess.run(["rm", "-rf", b + ".asan.dSYM"])
    if not bad:
        os.remove(b + ".fdg")
    return seed, "; ".join(bad) or None, False


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--fledge", required=True)
    p.add_argument("--count", type=int, default=100)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--jobs", type=int, default=4)
    p.add_argument("--rounds", type=int, default=300)
    p.add_argument("--out", default=None)
    p.add_argument("--asan", action="store_true")
    a = p.parse_args()
    a.out = a.out or tempfile.mkdtemp(prefix="cachefuzz-")
    os.makedirs(a.out, exist_ok=True)
    fails = skipped = 0
    with ThreadPoolExecutor(a.jobs) as ex:
        for seed, err, skip in ex.map(lambda s: one(a, s), range(a.seed, a.seed + a.count)):
            if skip:
                skipped += 1
                print(f"skip {seed}: {err}", file=sys.stderr)
            elif err:
                fails += 1
                print(f"FAIL {seed}: {err}")
    print(f"cachefuzz: {a.count - fails - skipped} right, {fails} wrong, {skipped} did not compile ({a.out})")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
