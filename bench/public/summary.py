#!/usr/bin/env python3
"""Writes the wins/ties/losses table of bench/public/README.md (between <!-- summary --> markers) from each suite's
summary.json. A win: Fledge (release build, or the interpreter in interpreter tables) is more than 3% better than
the best other language of that row; a tie: within 3%."""
import json, os

HERE = os.path.dirname(os.path.abspath(__file__))
SUITES = [("clbg", "Benchmarks Game"), ("plb2", "plb2"), ("kostya", "kostya/benchmarks"), ("hanabi", "hanabi1224 PLB"),
          ("awfy", "Are We Fast Yet"), ("techempower", "TechEmpower test types")]
KINDS = {"compiled s": "compiled, time", "compiled mb": "compiled, memory", "interp s": "interpreters, time",
         "interp mb": "interpreters, memory", "rps": "requests/s"}


def main():
    rows = ["| suite | table | wins | ties | losses | biggest losses |", "|---|---|---:|---:|---:|---|"]
    for d, name in SUITES:
        p = os.path.join(HERE, d, "summary.json")
        if not os.path.exists(p):
            rows.append(f"| [{name}]({d}/README.md) | not measured | | | | |")
            continue
        for k, v in json.load(open(p)).items():
            losses = "; ".join(v["loss"][:3]) + (" ..." if len(v["loss"]) > 3 else "")
            rows.append(f"| [{name}]({d}/README.md) | {KINDS.get(k, k)} | {len(v['win'])} | {len(v['tie'])} | "
                        f"{len(v['loss'])} | {losses} |")
    readme = os.path.join(HERE, "README.md")
    r = open(readme).read()
    a, b = r.index("<!-- summary -->") + len("<!-- summary -->"), r.index("<!-- /summary -->")
    open(readme, "w").write(r[:a] + "\n\n" + "\n".join(rows) + "\n\n" + r[b:])


if __name__ == "__main__":
    main()
