#!/usr/bin/env python3
"""Prints the Markdown tables of bench/flagship/README.md from results.json (bench.py) and repair.json (repair.py).
Marks and charts come after: python3 bench/marks.py FILE && python3 bench/charts.py FILE."""
import json, os, statistics

HERE = os.path.dirname(os.path.abspath(__file__))


PORTS = ["C#", "C# AOT", "Java", "Kotlin", "Go", "Swift", "Zig"]


def row(name, vals, fmt):
    print(f"| {name} | " + " | ".join(fmt(v) if v is not None else "–" for v in vals) + " |")


def perf():
    r = json.load(open(os.path.join(HERE, "results.json")))
    run = r["run"]
    t, m = run["time_s"], run["memory_mb"]
    ports = [c for c in PORTS if c in t]
    cols = ["Fledge release", "Fledge fast", "Rust", *ports]
    head = "| | " + " | ".join(cols) + " |\n|---|" + "---:|" * len(cols)
    print("Run time (s, best of %d) and peak memory (MB, median), load %.0f–%.0f:\n" % (r["runs"], *run["load"]))
    print(head)
    g = lambda d, c: d.get(c)
    row("all cores, s", [g(t, c) for c in cols], lambda v: f"{v:.3g}")
    row("1 thread, s", [None if c == "Fledge fast" else g(t, "Fledge release, 1 thread" if c == "Fledge release" else c + ", 1 thread") for c in cols], lambda v: f"{v:.3g}")
    row("peak memory, MB", [g(m, c) for c in cols], lambda v: f"{v:.0f}")
    row("peak memory, 1 thread, MB", [None if c == "Fledge fast" else g(m, "Fledge release, 1 thread" if c == "Fledge release" else c + ", 1 thread") for c in cols], lambda v: f"{v:.0f}")
    print("\n| | Fledge run (JIT) | Fledge interp |\n|---|---:|---:|")
    print(f"| all cores, s | {t['Fledge run (JIT)']:.3g} | {t['Fledge interp']:.3g} |")
    print(f"| peak memory, MB | {m['Fledge run (JIT)']:.0f} | {m['Fledge interp']:.0f} |")
    if "build" in r:
        b = r["build"]["build_s"]
        bcols = ["Fledge", "Rust", *[c for c in PORTS if any(c in v for v in b.values())]]
        print("\nBuild time (s, best of %d), load %.0f–%.0f:\n" % (r["runs"], *r["build"]["load"]))
        print("| | " + " | ".join(bcols) + " |\n|---|" + "---:|" * len(bcols))
        for k, v in b.items():
            row(k, [v.get(c) for c in bcols], lambda x: f"{x:.3g}")
    s = r["size"]
    scols = [c for c in cols if c in s]
    print("\nBinary size (KB):\n\n| | " + " | ".join(scols) + " |\n|---|" + "---:|" * len(scols))
    for k in ("as built", "stripped"):
        row(k, [s[c].get(k) for c in scols], lambda x: f"{x / 1024:.0f}")
    src = r["source"]
    lcols = [c for c in ["Fledge", "Rust", "C#", "Java", "Kotlin", "Go", "Swift", "Zig"] if c in src]
    print("\nSource:\n\n| | " + " | ".join(lcols) + " |\n|---|" + "---:|" * len(lcols))
    row("lines", [src[c]["lines_raw"] for c in lcols], str)
    row("lines without comments and blank lines", [src[c]["lines"] for c in lcols], str)
    row("tokens (o200k_base)", [src[c]["tokens"] for c in lcols], str)


FIXERS = {"fdg": ["fledge fix"], "rs": ["cargo fix", "clippy --fix", "machine-applicable", "any suggestion"]}


def repair():
    rep = json.load(open(os.path.join(HERE, "repair.json")))
    f = [x["fdg"] for x in rep if "fdg" in x]
    r = [x["rs"] for x in rep if "rs" in x]
    both = [x for x in rep if "fdg" in x and "rs" in x]
    bf, br = [x["fdg"] for x in both], [x["rs"] for x in both]
    n = lambda xs, k, v: sum(1 for x in xs if x.get(k) == v)
    of = lambda k, xs: f"{k} of {len(xs)}"  # text, so marks.py leaves these rows alone
    rfix = lambda x: any(x.get(k) == "fixed" for k in FIXERS["rs"])
    found = lambda x: x["detected"] in ("compile error", "warning")
    print(f"\n{len(rep)} mistakes; {len(both)} in both versions, {len(f) - len(both)} only in Fledge, "
          f"{len(r) - len(both)} only in Rust.\n")
    print(f"The {len(both)} mistakes that both versions have (higher is better):\n")
    print("| | Fledge | Rust |\n|---|---:|---:|")
    print(f"| found by the compiler | {sum(map(found, bf))} | {sum(map(found, br))} |")
    print(f"| found by the compiler or clippy | {sum(map(found, bf))} | {sum(1 for x in br if found(x) or x.get('clippy'))} |")
    print(f"| first message points to the right line | {n(bf, 'right_line', True)} | {n(br, 'right_line', True)} |")
    print(f"| fixed by one `fledge fix` / `cargo fix` | {n(bf, 'fledge fix', 'fixed')} | {n(br, 'cargo fix', 'fixed')} |")
    print(f"| fixed by one `fledge fix` / best of four Rust tools | {n(bf, 'fledge fix', 'fixed')} | {sum(map(rfix, br))} |")
    cc = [x for x in both if x["fdg"]["detected"] == "compile error" and x["rs"]["detected"] == "compile error"]
    print(f"\nSize of the compiler's messages in tokens, for the {len(cc)} mistakes that are compile errors in both:\n")
    print("| | Fledge | Rust |\n|---|---:|---:|")
    tf, tr = [x["fdg"]["tokens"] for x in cc], [x["rs"]["tokens"] for x in cc]
    print(f"| median | {statistics.median(tf):.0f} | {statistics.median(tr):.0f} |")
    print(f"| mean | {statistics.mean(tf):.0f} | {statistics.mean(tr):.0f} |")
    print(f"\nAll {len(rep)} mistakes, each in the versions where it is one:\n")
    print("| | Fledge | Rust |\n|---|---:|---:|")
    for d in ("compile error", "warning", "run-time error", "wrong report", "no effect"):
        print(f"| found as {d} | {of(n(f, 'detected', d), f)} | {of(n(r, 'detected', d), r)} |")
    print(f"| clippy flags a mistake that compiles | – | {of(sum(1 for x in r if x.get('clippy')), r)} |")
    print(f"| first message points to the right line | {of(n(f, 'right_line', True), f)} | {of(n(r, 'right_line', True), r)} |")
    print(f"| fixed by one `fledge fix` | {of(n(f, 'fledge fix', 'fixed'), f)} | – |")
    for k in FIXERS["rs"]:
        print(f"| fixed by one {k} | – | {of(n(r, k, 'fixed'), r)} |")
    print(f"| fixed by the best of the four Rust tools | – | {of(sum(map(rfix, r)), r)} |")
    # one row per mistake
    print("\n| mistake | kind | Fledge | Rust |\n|---|---|---|---|")
    for x in rep:
        cells = []
        for lang in ("fdg", "rs"):
            if lang not in x:
                cells.append("not a mistake here")
                continue
            d = x[lang]
            s = d["detected"]
            if s in ("compile error", "warning"):
                s += f", {d['tokens']} tok"
            s += ", line ✓" if d["right_line"] else (", line ✗" if d["detected"] not in ("no effect", "wrong report") else "")
            fixed = [k for k in FIXERS[lang] if d.get(k) == "fixed"]
            if lang == "rs" and d.get("clippy"):
                s += ", clippy ✓"
            s += (", **fixed**" + ("" if lang == "fdg" else f" ({', '.join(fixed)})")) if fixed else ", not fixed"
            cells.append(s)
        print(f"| {x['id']} | {x['kind']} | {cells[0]} | {cells[1]} |")


if os.path.exists(os.path.join(HERE, "results.json")):
    perf()
if os.path.exists(os.path.join(HERE, "repair.json")):
    repair()
