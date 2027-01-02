#!/usr/bin/env python3
"""Rank numeric cross-language benchmark rows. Run from any directory."""

import argparse
from collections import Counter
from dataclasses import dataclass
import json
import math
from pathlib import Path
import re
import sys

import marks

HERE = Path(__file__).resolve().parent
LOAD = re.compile(r"\bload (?:average |up to |about |~)?(\d+(?:\.\d+)?(?:[-–]\d+(?:\.\d+)?)?)", re.I)


def default_files():
    yield HERE / "README.md"
    yield HERE / "compile.md"
    for pattern in ("*/README.md", "shaders/*/README.md", "public/*/README.md"):
        for path in sorted(HERE.glob(pattern)):
            if "untuned" not in path.parts:
                yield path


def cells(line):
    return [marks.plain(c) for c in line.strip().strip("|").split("|")]


def attr(chart, key):
    match = re.search(fr'\b{key}="([^"]*)"', chart)
    return match[1].strip() if match else ""


HEADING_UNITS = {", mb": "MB", ", kb": "KB", ", milliseconds": "ms", ", nanoseconds a call": "ns"}


def metric(table, row, unit):
    # The chart, not the surrounding section, determines the unit.
    name = table.lower()
    label = row.lower()
    if not unit:  # a table without a chart can say it in its heading
        unit = next((u for end, u in HEADING_UNITS.items() if name.endswith(end)), "")
    if unit == "MB" or "server memory" in name:
        return "Memory", "MB"
    if unit == "KB" or "binary, kb" in label:
        return "Program size", "KB"
    if unit in ("tokens", "lines"):
        return unit.title(), unit
    if not unit:
        if "tokens" in label or label == "lines" or "tokens" in name or "lines" in name:
            kind = "lines" if label == "lines" or name.endswith("lines") else "tokens"
            return kind.title(), kind
        if name.endswith(", ms"):
            unit = "ms"
        elif name.endswith(", seconds") or "thread" in name or re.fullmatch(r"\d+ threads?", label):
            unit = "s"
        else:
            return "Agent tasks", "count"
    if unit == "x":
        return "Speedup", unit
    if unit.endswith("/s"):
        return "Throughput", unit
    if name.startswith("start-up") or label.startswith("start and load"):
        return "Startup", unit
    if "latency" in name or "p99" in label or "p50" in label:
        return "Latency", unit
    if "gpu time" in name:
        return "GPU time", unit
    if not label.startswith("run time") and re.search(r"\b(build|check|compile)\b", name + " " + label):
        return "Build", unit
    return "Run time", unit


@dataclass
class Row:
    source: str
    line: int
    table: str
    task: str
    kind: str
    unit: str
    higher: bool
    load: str
    fledge: dict
    others: dict

    def best(self, values):
        return (max if self.higher else min)(values.values())

    def primary(self):
        for label in ("fledge release", "fledge --release", "fledge release after", "fledge"):
            for mode, value in self.fledge.items():
                if mode.lower() == label:
                    return mode, value
        value = self.best(self.fledge)
        return next((k, v) for k, v in self.fledge.items() if v == value)

    def result(self, value):
        target = self.best(self.others)
        if value == target:
            return "equal"
        per_kb = self.kind == "Program size" and marks.size_table(self.table, self.task)
        if per_kb:  # in pages (marks.PAGE)
            a, b = marks.pages(value, per_kb), marks.pages(target, per_kb)
            return "narrow win" if a == b and value < target else "narrow loss" if a == b else "win" if a < b else "loss"
        close = marks.ties(value, target, marks.TOL, self.higher)
        if (value > target) == self.higher:
            return "narrow win" if close else "win"
        return "narrow loss" if close else "loss"

    def gap(self):
        value = self.primary()[1]
        target = self.best(self.others)
        a, b = (target, value) if self.higher else (value, target)
        return a / b if b else float("inf") if a else 1


def scan(path):
    lines = path.read_text(encoding="utf-8").splitlines()
    source = path.relative_to(HERE.parent).as_posix() if path.is_relative_to(HERE.parent) else path.as_posix()
    section = heading = chart = ""
    load = "?"
    i = 0
    while i + 1 < len(lines):
        line = lines[i]
        i += 1
        if line.startswith("#"):
            heading = line.lstrip("# ").strip()
            chart = ""
            if line.startswith("## "):
                section, load = heading, "?"
        if line.startswith("<!-- chart:"):
            chart = line
        match = LOAD.search(line)
        if match and not line.startswith("|"):
            load = match[1]
        if not line.startswith("|") or not re.fullmatch(r"\|[-:| ]+\|", lines[i]):
            continue
        cols = cells(line)[1:]
        higher = marks.direction(chart, lines[i - 2] if i >= 2 else "")
        unit = attr(chart, "unit")
        table = attr(chart, "title") or heading
        if not chart and heading != section and section:
            table = f"{section}: {heading}"
        skip = "xeon" in chart.lower() or "largest difference" in heading.lower() or "Why they differ" in cols
        chart = ""
        if skip or not any(c.lower().startswith("fledge") for c in cols):
            continue
        i += 1
        while i < len(lines) and lines[i].startswith("|"):
            task, *data = cells(lines[i])
            i += 1
            if len(data) != len(cols):
                raise ValueError(f"{path}:{i}: wrong number of columns")
            # Image ratios for groups are ranges. Only compare single pictures.
            if "smallest" in cols and any(re.search(r"\d-\d", v) for v in data):
                continue
            score = higher
            if task in ("compiles at first try", "correct output in the end") and all(
                    re.fullmatch(r"\d+ / \d+", v) for v in data) and len({v.split("/")[-1] for v in data}) == 1:
                score = True
                samples = [("", [v.split("/")[0] for v in data])]
            elif "lines / tokens" in task or ("lines / tokens" in table and "/" in data[0]):
                parts = [[s.strip() for s in v.split("/")] for v in data]
                samples = [(u, [p[k] if len(p) == 2 else "" for p in parts])
                           for k, u in enumerate(("lines", "tokens"))]
            else:
                samples = [(unit, data)]
            for sample_unit, sample in samples:
                values = {c: n for c, v in zip(cols, sample) if (n := marks.number(v)) is not None}
                own = {c: v for c, v in values.items() if c.lower().startswith("fledge")}
                others = {c: v for c, v in values.items() if c not in own}
                if not own or not others:
                    continue
                kind, u = metric(table, task, sample_unit)
                if "smallest" in cols:
                    kind, u = "Image size", "ratio"
                # The owner's rules of 21 December: the speedup of many threads over one is shown, not ranked (a
                # fast single thread makes it small); memory is compared at the same number of threads
                if kind == "Speedup" and "over 1 thread" in table:
                    continue
                if kind == "Memory":
                    one = lambda c: "1 thread" in c
                    if not all(map(one, own)):
                        own = {c: v for c, v in own.items() if not one(c)}
                        others = {c: v for c, v in others.items() if not one(c)}
                    if not own or not others:
                        continue
                # languages with their runtime against static Fledge, the rest with each other (marks.py)
                byte = kind == "Program size" and marks.bytecode_split(cols)
                if byte:
                    pick = lambda d, inside: {c: v for c, v in d.items() if (cols.index(c) in byte) == inside}
                    for inside in (False, True):
                        if pick(own, inside) and pick(others, inside):
                            yield Row(source, i, table, task, kind, u, score, load, pick(own, inside), pick(others, inside))
                    continue
                yield Row(source, i, table, task, kind, u, score, load, own, others)


def chart_rows(summary):
    # Keep chart comparisons separate. Some also appear in the Markdown tables.
    for group in [*summary["groups"], summary["channels"], summary["latency"], *summary["public"]]:
        for name, m in group["metrics"].items():
            if name == "process" and group["id"].startswith("public-"):
                continue  # Count all builds from the repeat tables below, including this baseline.
            labels = {l["id"]: l["name"] for l in m.get("languages", group["languages"])}
            base = group["baseline"]
            table = f"{group['id']} / {name}"
            if not m["tests"] or any(len(v) != len(m["tests"]) for v in m["series"].values()):
                raise ValueError(f"{table}: incomplete chart")
            for i, task in enumerate(m["tests"]):
                others = {labels[k]: values[i] for k, values in m["series"].items()
                          if not k.startswith("fledge") and values[i] is not None}
                value = m["series"][base][i]
                if value is None or not others:
                    raise ValueError(f"{table} / {task}: missing baseline or competitor")
                yield Row("bench/summary.json", i + 1, table, task, m["title"], m["unit"],
                          m["better"] == "higher", "?", {labels[base]: value}, others)
                if group["id"] in ("pipe", "rtt"):
                    fast = m["series"]["fledge-fast"][i]
                    if fast is None:
                        raise ValueError(f"{table} / {task}: missing fast result")
                    yield Row("bench/summary.json", i + 1, table + " (fast)", task, m["title"], m["unit"],
                              m["better"] == "higher", "?", {labels["fledge-fast"]: fast}, others)

    # The public repeat tables show median CPU time for each measured build.
    for group in summary["public"]:
        for i, (task, test) in enumerate(group["tests"].items(), 1):
            repeats = test.get("repeats", {})
            if not any("cpu_ms" in r for r in repeats.values()):
                continue
            others = {k: v["cpu_ms"] for k, v in repeats.items() if not k.startswith("Fledge ")}
            if not others:
                continue
            for name, sample in repeats.items():
                if name.startswith("Fledge "):
                    yield Row("bench/summary.json", i, f'{group["id"]} / process ({name})', task,
                              "Process CPU time", "ms", False, "?", {name: sample["cpu_ms"]}, others)

    # The RTT CPU table has one observation per process across all eight profiles.
    latency = summary["latency"]
    if cpu := latency.get("process_ms"):
        labels = {lang["id"]: lang["name"] for lang in latency["languages"]}
        others = {labels[k]: v["median"] for k, v in cpu.items() if not k.startswith("fledge")}
        for key, suffix in (("fledge", ""), ("fledge-fast", " (fast)")):
            yield Row("bench/summary.json", 1, "rtt / process" + suffix, "all profiles", "Process CPU time",
                      "ms", False, "?", {labels[key]: cpu[key]["median"]}, others)


def standings(rows, allow_ties=False):
    counts = Counter()
    for r in rows:
        mode, value = r.primary()
        if not all(math.isfinite(x) for x in [*r.fledge.values(), *r.others.values()]):
            raise ValueError(f"{r.source}:{r.line}: non-finite result for {mode}")
        counts[r.result(value)] += 1
    if not counts:
        raise ValueError("no comparisons")
    if allow_ties:
        return dict(total=sum(counts.values()), won=counts["win"],
                    tied=counts["narrow win"] + counts["equal"] + counts["narrow loss"], lost=counts["loss"])
    return dict(total=sum(counts.values()), won=counts["win"] + counts["narrow win"],
                equal=counts["equal"], lost=counts["loss"] + counts["narrow loss"])


def require_first(rows, charts, *, allow_ties=False):
    results = {"tables": standings(rows, allow_ties), "charts": standings(charts, allow_ties)}
    ok = all(r["total"] == r["won"] + r.get("tied", 0) for r in results.values())
    print(json.dumps({"ok": ok, **results}))
    return 0 if ok else 1


def group(rows, key):
    groups = {}
    for row in rows:
        groups.setdefault(key(row), []).append(row)
    return sorted(groups.items())


def describe(results):
    counts = Counter(results)
    return f"{sum(counts.values())} | {counts['win']} | {counts['narrow win']} | {counts['equal']} | {counts['narrow loss']} | {counts['loss']}"


def scoreboard(rows, key, title):
    print(f"| {title} | all | win | narrow win | equal | narrow loss | loss |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    for name, subset in group(rows, key):
        print(f"| {name} | {describe(r.result(r.primary()[1]) for r in subset)} |")
    print(f"| **Total** | {describe(r.result(r.primary()[1]) for r in rows)} |\n")


def report(rows, charts):
    print("""# Benchmark standings

Generated by `python3 bench/losses.py > bench/LOSSES.md`. Use `--json` for all rows, modes and rivals.
Each row compares Fledge with the best other language in that table. The main column is release for compiled
tables, the best available run or interpreter value for scripting, and direct Metal where both shader paths appear.
See the separate counts below for each mode. A fast build can win while release loses.

`python3 bench/losses.py --require-first --allow-ties` checks the goal that every comparison wins or ties. Since the owner's
decision of 22 Dec it is no longer a condition of the 1.0 tag: rows still lost go to 1.1 and keep a reason here.
A tie includes equality and either narrow result, up to 3% of the larger magnitude as in `marks.py`.
Program sizes tie when they take as many pages of 16 KB (macOS on ARM64), as in `marks.py`. C#, C# AOT, Java and
Kotlin are measured with their runtime and compared with the static Fledge build; the rest with Fledge built with
`--shared-runtime` (bench/sizes.py).
The tables keep the exact order. Run without `--allow-ties` to check for outright first place.
Gap is Fledge divided by the best rival, inverted for rates, speedup and scores where higher is better.

These are table rows, including repeated summaries and thread counts. They are not independent trials.
The speedup of 28 threads over 1 is not ranked, and memory is compared at the same number of threads (the
owner's decision of 21 December).
Data comes from the checked-in pages, including `public/*` and `shaders/real`. See each page for dates and
conditions. Early runs used a clock that could jump. Small differences under load need a fresh run.
The counts include local comparisons. The December 18 [merkletrees](public/hanabi/README.md#fledge-ports)
results use regions and cannot establish a win under Hanabi rules.
A missing result, a range, an error bound or a table with no rival cannot establish a win. The old Xeon table
is outside this comparison. Size includes managed packages without their runtime. See the notes below.

## Results by metric
""")
    scoreboard(rows, lambda r: r.kind, "Metric")
    print("## Results by page\n")
    scoreboard(rows, lambda r: r.source, "Page")
    if charts:
        print("## Website charts, counted separately\n")
        print("Each chart compares its baseline with every other language in summary.json, including alternate")
        print("builds and engines. Both channel builds count separately. Public suites use their own baselines for time and memory.")
        print("Each public build with CPU samples is compared by median process CPU time. These rows overlap the tables")
        print("above. Use `--charts --json` for each chart point. The index starts at one within each chart.\n")
        scoreboard(charts, lambda r: r.table, "Chart")
    print("## Each Fledge column against other languages\n")
    print("| Column | all | win | narrow win | equal | narrow loss | loss |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    for mode in sorted({c.lower() for r in rows for c in r.fledge}):
        print(f"| {mode} | {describe(r.result(v) for r in rows for c, v in r.fledge.items() if c.lower() == mode)} |")
    print("\n## Strict memory target\n")
    for lang in ("C", "Rust"):
        pairs = [(r, min(values)) for r in rows if r.kind == "Memory"
                 if (values := [v for k, v in r.others.items() if re.search(fr'(?<!\w){lang}(?![\w+#])', k, re.I)])]
        below = sum(r.primary()[1] < v for r, v in pairs)
        print(f"- Below {lang} in {below} of {len(pairs)} rows that include it.")
    print()
    for kind, subset in group(rows, lambda r: r.kind):
        losses = [r for r in subset if r.result(r.primary()[1]) in ("loss", "narrow loss")]
        if not losses:
            continue
        print(f"## {kind} below first place ({len(losses)} rows)\n")
        print("| gap | unit | table and source line | row | Fledge | mode | rival | best is | load |")
        print("|---:|---|---|---|---:|---|---:|---|---|")
        for r in sorted(losses, key=Row.gap, reverse=True):
            mode, value = r.primary()
            target = r.best(r.others)
            best = ", ".join(c for c, v in r.others.items() if v == target)
            narrow = " (tie)" if r.result(value) == "narrow loss" else ""
            gap = f"{r.gap():.3f}x" if math.isfinite(r.gap()) else "rounded to zero"
            print(f"| {gap}{narrow} | {r.unit} | {r.source}:{r.line} {r.table} | {r.task} | "
                  f"{value:g} | {mode} | {target:g} | {best} | {r.load} |")
        print()
    print((HERE / "losses-notes.md").read_text(encoding="utf-8").rstrip())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--charts", action="store_true", help="only summary.json, in JSON format")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--require-first", action="store_true", help="fail unless every table and chart comparison is a strict win")
    parser.add_argument("files", nargs="*", type=Path)
    parser.add_argument("--allow-ties", action="store_true", help="accept ties within the benchmark tolerance for 1.0")
    args = parser.parse_args()
    if args.allow_ties and not args.require_first:
        parser.error("--allow-ties requires --require-first")
    if args.require_first and (args.files or args.json or args.charts):
        parser.error("--require-first always checks all tables and charts")
    if args.files and args.charts:
        parser.error("--charts reads only summary.json")
    charts = [] if args.files else list(chart_rows(json.loads((HERE / "summary.json").read_text(encoding="utf-8"))))
    files = dict.fromkeys(p.resolve() for p in (args.files or default_files()))
    rows = charts if args.charts else [r for p in files for r in scan(p)]
    sys.stdout.reconfigure(encoding="utf-8")
    if args.require_first:
        import summary
        if (HERE / "summary.json").read_text(encoding="utf-8") != summary.dump(summary.build()) + "\n":
            parser.error("bench/summary.json is stale")
        return require_first(rows, charts, allow_ties=args.allow_ties)
    if args.json or args.charts:
        json.dump([dict(vars(r), mode=r.primary()[0], result=r.result(r.primary()[1]),
                        modes={c: r.result(v) for c, v in r.fledge.items()}) for r in rows], sys.stdout, indent=2)
        print()
    else:
        report(rows, charts)


if __name__ == "__main__":
    sys.exit(main())
