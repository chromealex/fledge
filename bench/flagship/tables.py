#!/usr/bin/env python3
"""Prints the Markdown tables of bench/flagship/README.md from results.json (bench.py) and repair.json (repair.py).
Marks and charts come after: python3 bench/marks.py FILE && python3 bench/charts.py FILE."""
import json, os, statistics

HERE = os.path.dirname(os.path.abspath(__file__))


def perf():
    r = json.load(open(os.path.join(HERE, "results.json")))
    run = r["run"]
    print("Run time (s, best of %d) and peak memory (MB, median), load %.0f–%.0f:\n" % (r["runs"], *run["load"]))
    print("| | Fledge release | Fledge fast | Rust |\n|---|---:|---:|---:|")
    t, m = run["time_s"], run["memory_mb"]
    print(f"| all cores, s | {t['Fledge release']:.3g} | {t['Fledge fast']:.3g} | {t['Rust']:.3g} |")
    print(f"| 1 thread, s | {t['Fledge release, 1 thread']:.3g} | – | {t['Rust, 1 thread']:.3g} |")
    print(f"| peak memory, MB | {m['Fledge release']:.0f} | {m['Fledge fast']:.0f} | {m['Rust']:.0f} |")
    print("\n| | Fledge run (JIT) | Fledge interp |\n|---|---:|---:|")
    print(f"| all cores, s | {t['Fledge run (JIT)']:.3g} | {t['Fledge interp']:.3g} |")
    print(f"| peak memory, MB | {m['Fledge run (JIT)']:.0f} | {m['Fledge interp']:.0f} |")
    b = r["build"]["build_s"]
    print("\nBuild time (s, best of %d), load %.0f–%.0f:\n" % (r["runs"], *r["build"]["load"]))
    print("| | Fledge | Rust |\n|---|---:|---:|")
    for k, v in b.items():
        print(f"| {k} | {v['Fledge']:.3g} | {v['Rust']:.3g} |")
    s = r["size"]
    print("\nBinary size (KB):\n\n| | Fledge release | Fledge fast | Rust |\n|---|---:|---:|---:|")
    for k in ("as built", "stripped"):
        print(f"| {k} | {s['Fledge release'][k] / 1024:.0f} | {s['Fledge fast'][k] / 1024:.0f} | {s['Rust'][k] / 1024:.0f} |")
    src = r["source"]
    print("\nSource:\n\n| | Fledge | Rust |\n|---|---:|---:|")
    print(f"| lines | {src['Fledge']['lines_raw']} | {src['Rust']['lines_raw']} |")
    print(f"| lines without comments and blank lines | {src['Fledge']['lines']} | {src['Rust']['lines']} |")
    print(f"| tokens (o200k_base) | {src['Fledge']['tokens']} | {src['Rust']['tokens']} |")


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
