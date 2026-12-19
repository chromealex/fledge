#!/usr/bin/env python3
"""Sums the statistics of fuzz runs: core-hours, programs or inputs, and findings per target.

    report.py DIR...      each DIR is an --out of run.py, parsefuzz.py or decfuzz.py, or of campaign.sh
"""
import json
import os
import sys


def runs(path):
    """The last line of each worker run in a stats.jsonl (the counters only grow within a run)."""
    last = {}
    for line in open(path):
        try:
            s = json.loads(line)
        except ValueError:
            continue
        key = (s.get("worker", 0), round(s["start"]))
        last[key] = s
    return list(last.values())


def main():
    tot = {}
    for d in sys.argv[1:]:
        for root, _, files in os.walk(d):
            if "stats.jsonl" not in files:
                continue
            rs = runs(os.path.join(root, "stats.jsonl"))
            if not rs:
                continue
            kind = "lsp" if rs[0].get("worker") == "lsp" else "public" if rs[0].get("worker") == "public" else "hot" if rs[0].get("worker") == "hot" else "race" if rs[0].get("worker") == "race" else "diff" if "programs" in rs[0] else ("dec" if "batches" in rs[0] else "front")
            t = tot.setdefault(kind, {"hours": 0.0, "count": 0, "findings": 0, "asan": 0})
            for s in rs:
                t["hours"] += s["seconds"] / 3600
                t["count"] += s.get("programs", s.get("inputs", 0))
                t["findings"] += s.get("findings", 0)
                t["asan"] += s.get("asan", 0)
    names = {"diff": "differential programs (7 modes)", "front": "front end (check/fmt/outline)", "dec": "module decoders (7 modes)",
             "hot": "edits of running programs", "race": "aliases in parallel code (race check, ThreadSanitizer)",
             "public": "public benchmark ports, changed sizes and inputs (6 modes)",
             "lsp": "fledge lsp sessions (changed programs, requests anywhere)"}
    print("| target | core-hours | programs / inputs | findings |")
    print("|---|---|---|---|")
    for k, t in tot.items():
        extra = f" ({t['asan']} also under ASan+UBSan)" if t["asan"] else ""
        print(f"| {names[k]} | {t['hours']:.2f} | {t['count']}{extra} | {t['findings']} |")


if __name__ == "__main__":
    main()
