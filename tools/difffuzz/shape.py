#!/usr/bin/env python3
"""Programs of one shape of the generator alone, instead of a mix of all. A shape is a method NAME_stmt of gen.Gen that
makes whole functions: texts, nest, edges, inner, move, replace, keep, parts, grow, mixed, choice, lend, ...

Usage: shape.py SHAPE FLEDGE FROM-TO [MODES]   run the programs with these seeds in the modes (jit,release) and with ASan
       shape.py SHAPE --write DIR FROM-TO      only write them to DIR/SHAPE-SEED.fdg
A program is bad if the modes differ, if one crashes, or if it prints "SELFCHECK failed"."""
import collections, concurrent.futures, os, shutil, sys, tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gen, run


def program(shape, seed):
    g = gen.Gen(seed, False)
    g.extra, g.uses, g.lines, g.ind, g.scopes, g.hoist, g.loops, g.cur = [], set(), [], 1, [[], []], [], 0, None
    getattr(g, shape + "_stmt")()
    return "\n".join(["use " + u for u in sorted(g.uses)] + g.extra + ["fn main() {"] + g.lines + ["}"]) + "\n"


def main():
    shape, a = sys.argv[1], sys.argv[2:]
    write = a[0] == "--write"
    first, last = map(int, a[2 if write else 1].split("-"))
    if write:
        os.makedirs(a[1], exist_ok=True)
        for seed in range(first, last):
            with open(os.path.join(a[1], f"{shape}-{seed}.fdg"), "w") as f:
                f.write(program(shape, seed))
        return 0
    modes = (a[2] if len(a) > 2 else "jit,release").split(",")

    def one(seed):
        d = tempfile.mkdtemp()
        try:
            got, why = run.Runner(os.path.abspath(a[0]), d).run(program(shape, seed), modes, True, False)
        finally:
            shutil.rmtree(d, ignore_errors=True)
        if got is None:
            return seed, {"rejected": str(why)[:170]}
        return seed, {k: str(v)[:170] for k, v in got.items()} if run.differs(got) else None

    bad, why = [], collections.Counter()
    with concurrent.futures.ThreadPoolExecutor(5) as ex:
        for seed, got in ex.map(one, range(first, last)):
            if got:
                bad.append(seed)
                if len(bad) < 4:
                    print(seed, got, flush=True)
                for k, v in got.items():
                    why[k] += "crash" in v or "SELFCHECK" in v
    print(f"{shape}: {last - first - len(bad)} of {last - first} good; bad: {bad} {dict(why)}")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
