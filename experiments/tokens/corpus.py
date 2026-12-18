"""The programs that are measured: every Fledge file of the repo, and the Rust and Python versions of the same
programs where they exist."""
import glob
import os

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
BENCHES = ["collatz", "fib", "matmul", "nbody", "pipeline", "points", "sieve", "sort", "text", "trees", "words"]


def rel(p):
    return os.path.relpath(p, ROOT)


def g(pat):
    return sorted(glob.glob(os.path.join(ROOT, pat), recursive=True))


def groups():
    """{group: {"fdg": [files], "rs": [files], "py": [files]}}; rs and py only where they implement the same program."""
    out = {}
    out["logscope"] = {"fdg": g("bench/flagship/fdg/*.fdg"), "rs": g("bench/flagship/rs/src/*.rs"), "py": []}
    out["minidb"] = {"fdg": g("bench/big/fdg/*.fdg"), "rs": g("bench/big/rs/*.rs"), "py": []}
    b = {"fdg": [], "rs": [], "py": []}
    for name in BENCHES:
        for ext in b:
            b[ext] += g(f"bench/{name}/{name}.{ext}")
    out["benches"] = b
    m = {"fdg": [], "rs": [], "py": []}
    for f in g("bench/modules/*/*.fdg"):
        d, base = os.path.dirname(f), os.path.basename(f)[:-4]
        rs = [x for x in glob.glob(os.path.join(d, "**", base + ".rs"), recursive=True) if "/target/" not in x]
        py = os.path.join(d, base + ".py")
        m["fdg"].append(f)
        m["rs"] += rs[:1]
        if os.path.exists(py):
            m["py"].append(py)
    out["module benches"] = m
    out["tests"] = {"fdg": g("tests/**/*.fdg"), "rs": [], "py": []}
    out["std"] = {"fdg": g("std/*.fdg"), "rs": [], "py": []}
    return out


def pairs():
    """Programs that exist in Fledge and Rust (and maybe Python): [(name, fdg files, rs files, py files)]."""
    out = [("logscope", g("bench/flagship/fdg/*.fdg"), g("bench/flagship/rs/src/*.rs"), []),
           ("minidb", g("bench/big/fdg/*.fdg"), g("bench/big/rs/*.rs"), [])]
    for name in BENCHES:
        f, r, p = g(f"bench/{name}/{name}.fdg"), g(f"bench/{name}/{name}.rs"), g(f"bench/{name}/{name}.py")
        if f and r:
            out.append((name, f, r, p))
    for f in g("bench/modules/*/*.fdg"):
        d, base = os.path.dirname(f), os.path.basename(f)[:-4]
        rs = [x for x in glob.glob(os.path.join(d, "**", base + ".rs"), recursive=True) if "/target/" not in x]
        py = os.path.join(d, base + ".py")
        if rs:
            out.append((os.path.basename(d) + "/" + base, [f], rs[:1], [py] if os.path.exists(py) else []))
    return out
