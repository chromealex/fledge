#!/bin/bash
# The summary of the benchmarks: bench/charts.py gives the committed files again, summary.json is sound, README.md holds only
# the two summary charts, the relative links of README.md and bench/*.md lead somewhere, and the mistakes that are put
# into programs (bench/*/repair) still fit them.
cd "$(dirname "$0")/.." || exit 1
command -v python3 > /dev/null || { echo "SKIP bench.sh: no python3"; exit 0; }
tmp=$(mktemp -d); trap 'rm -rf "${tmp:?}"' EXIT
git ls-files README.md 'bench/*.py' 'bench/*.json' 'bench/*.md' 'bench/charts/*' | grep -vE '^bench/(public|modules|zero)/' |
    tar cf - -T - | tar xf - -C "$tmp"
tar cf - bench/public/{clbg,plb2,kostya,hanabi,awfy}/results.json bench/public/*/*.jsonl | tar xf - -C "$tmp" || exit 1
bad=0
python3 bench/parallel/test_channel_latency.py || bad=1
# Ruby 4 predefines Set. Check that the unmodified Havlak uses SOM's storage.
if command -v ruby >/dev/null && ruby -e 'exit(RUBY_VERSION.to_i >= 4 ? 0 : 1)'; then
    (cd bench/public/awfy/programs/Ruby && ruby -r ../../som_set.rb harness.rb Havlak 1 1) >"$tmp/havlak.log" &&
        grep -q 'Total Runtime:' "$tmp/havlak.log" || { echo "FAIL Ruby Havlak"; bad=1; }
fi
(cd "$tmp" && python3 bench/charts.py) || { echo "FAIL bench/charts.py"; exit 1; }
for f in README.md bench/README.md bench/summary.json $(git ls-files 'bench/charts/*'); do
    cmp -s "$f" "$tmp/$f" || { echo "FAIL $f is not what python3 bench/charts.py writes: run it and commit"; bad=1; }
done
for f in "$tmp"/bench/charts/summary-*; do
    git ls-files --error-unmatch "bench/charts/${f##*/}" > /dev/null 2>&1 || { echo "FAIL bench/charts/${f##*/} is not committed"; bad=1; }
done
python3 - <<'PY' || bad=1
import json, os, re, subprocess, sys
bad = []
d = json.load(open("bench/summary.json", encoding="utf-8"))
if [g["id"] for g in d["groups"]] != ["compilers", "interpreters"]:
    bad.append("summary.json: groups")
for g in d["groups"]:
    for name, m in g["metrics"].items():
        where, langs, suites = f"summary.json, {g['id']} {name}", m.get("languages", g["languages"]), m.get("suites", g["suites"])
        if [t for s in suites for t in s["tests"]] != m["tests"] or len(set(m["tests"])) != len(m["tests"]):
            bad.append(f"{where}: the tests of the suites are not the tests of the metric")
        if set(m["tests"]) - set(d["tests"]) or set(m["series"]) - {l["id"] for l in langs} or set(m["series"]) != set(m["average"]):
            bad.append(f"{where}: a test or a language without description")
        for lang, s in m["series"].items():
            if len(s) != len(m["tests"]) or not all(v is None or v > 0 for v in s):
                bad.append(f"{where}: {lang} needs one value above 0, or null, for each test")
        if None in m["series"]["fledge"]:
            bad.append(f"{where}: a test without Fledge's value")
    if "gpu" not in g["metrics"] and not g.get("no_gpu"):
        bad.append(f"summary.json, {g['id']}: no GPU values and no reason")
for t, v in d["tests"].items():
    if not os.path.exists(v["source"]):
        bad.append(f"summary.json: {t}: no file {v['source']}")
readme = open("README.md", encoding="utf-8").read()
if re.search(r"^\|.*\|", readme, re.M):
    bad.append("README.md: a table; benchmark tables belong into bench/")
charts = set(re.findall(r"bench/charts/[\w.-]+", readme))
want = {f"bench/charts/summary-{g['id']}-{m}{n}{t}.svg" for g in d["groups"] for m in g["metrics"] for n in ("", "-narrow") for t in ("", "-dark")}
if charts != want:
    bad.append(f"README.md: charts other than the summary: {sorted(charts ^ want)}")
def anchor(h):
    h = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", h.strip()).lower()
    return re.sub(r"[^\w\- ]", "", h).replace(" ", "-")
files = subprocess.run(["git", "ls-files", "README.md", "bench/*.md"], capture_output=True, text=True).stdout.split()
for f in files:
    if "/upstream/" in f or "/docs/" in f:
        continue
    text = re.sub(r"^```.*?^```", "", open(f, encoding="utf-8").read(), flags=re.S | re.M)
    links = re.findall(r"\]\(([^)\s]+)\)", re.sub(r"`[^`\n]*`", "", text)) + re.findall(r'(?:src|srcset|href)="([^"]+)"', text)
    for l in links:
        if re.match(r"[a-z]+:", l):
            continue
        path, _, frag = l.partition("#")
        to = os.path.normpath(os.path.join(os.path.dirname(f), path)) if path else f
        if not os.path.exists(to):
            bad.append(f"{f}: broken link {l}")
        elif frag and to.endswith(".md") and frag not in {anchor(h) for h in re.findall(r"^#+ (.*)", open(to, encoding="utf-8").read(), re.M)}:
            bad.append(f"{f}: no heading for {l}")
for b in bad:
    print("FAIL", b)
sys.exit(bool(bad))
PY
# Rank actual values, including unmarked cells and rows where another Fledge mode is fastest.
python3 - "$tmp" <<'PY' || bad=1
from pathlib import Path
import sys
sys.path.insert(0, "bench")
import losses
p = Path(sys.argv[1]) / "rows.md"
p.write_text("""## Ten programs
### Against Java
<!-- chart: time unit=" s" title="Run time" caption="load 14-31" -->
| | Fledge fast | Fledge release | Java |
|---|---:|---:|---:|
| fib | 0.39 | 0.393 | 0.688 |
| sieve | 🟢 **1** | 2 | 1.5 |
<!-- chart: size unit=" KB" title="Program size" -->
| | Fledge release | Java |
|---|---:|---:|
| fib | 52 | 0.793 |
<!-- chart: memory unit=" MB" title="Peak memory" -->
| | Fledge release | Java |
|---|---:|---:|
| fib | 100 | 97 |
<!-- chart: speed unit=" req/s" higher title="Throughput" -->
| | Fledge interp | Fledge run | JS |
|---|---:|---:|---:|
| request | 1 | 1,003 | 1e3 |
| tie | 50 | 50 | 50 |
| none | – | n/a | 2 |
### Size of the source: lines / tokens
| | Fledge | Rust |
|---|---:|---:|
| demo | 7 / 100 | 8 / 50 |
### GPU time, ms
| | Fledge via SPIR-V | GLSL |
|---|---:|---:|
| demo | 1 | 2 |
""", encoding="utf-8")
rows = list(losses.scan(p))
assert [(r.kind, r.unit, r.result(r.primary()[1])) for r in rows] == [
    ("Run time", "s", "win"), ("Run time", "s", "loss"), ("Program size", "KB", "loss"),
    ("Memory", "MB", "narrow loss"), ("Throughput", "req/s", "narrow win"), ("Throughput", "req/s", "equal"),
    ("Lines", "lines", "win"), ("Tokens", "tokens", "loss"), ("GPU time", "ms", "win")]
assert rows[0].load == "14-31" and rows[1].others == {"Java": 1.5}
assert rows[4].result(rows[4].fledge["Fledge interp"]) == "loss"
assert rows[4].gap() == 1000 / 1003
# Strict mode still rejects equality and narrow losses in either input.
import contextlib, io
with contextlib.redirect_stdout(io.StringIO()):
    assert losses.require_first([rows[0]], [rows[4]]) == 0
    for i in [1, 3, 5]:
        assert losses.require_first([rows[i]], [rows[4]]) == 1
        assert losses.require_first([rows[0]], [rows[i]]) == 1
    try:
        losses.require_first([], [rows[4]])
    except ValueError:
        pass
    else:
        raise AssertionError("empty benchmark report passed")

# 1.0 accepts exact ties and both sides of the 3% boundary in tables and charts.
import json
from dataclasses import replace
with contextlib.redirect_stdout(io.StringIO()) as log:
    assert losses.require_first([rows[0], rows[3]], [rows[4], rows[5]], allow_ties=True) == 0
    assert json.loads(log.getvalue()) == {
        "ok": True, "tables": {"total": 2, "won": 1, "tied": 1, "lost": 0},
        "charts": {"total": 2, "won": 0, "tied": 2, "lost": 0}}
    for higher in (False, True):
        limit = replace(rows[3], higher=higher, fledge={"Fledge": 97 if higher else 100},
                        others={"C": 100 if higher else 97, "Rust": 90 if higher else 110})
        outside = replace(limit, fledge={"Fledge": 96.99 if higher else 100.01})
        assert losses.require_first([limit], [limit], allow_ties=True) == 0
        assert losses.require_first([outside], [limit], allow_ties=True) == 1
        assert losses.require_first([limit], [outside], allow_ties=True) == 1
    for bad in ([], [replace(limit, others={"C": float("nan")})]):
        try:
            losses.require_first([limit], bad, allow_ties=True)
        except ValueError:
            pass
        else:
            raise AssertionError("invalid results passed with ties")
import charts, marks
p.write_text("""<!-- chart: throughput unit=" req/s" title="Requests per second" -->
![Requests per second](charts/throughput.svg)

<!-- higher is better -->
| | Fledge | Rust |
|---|---:|---:|
| json | 10 | 8 |
<!-- chart: speedup unit="x" higher title="Speedup" -->
| | Fledge | Rust |
|---|---:|---:|
| sort | 2 | 4 |
<!-- chart: size unit=" KB" title="Code with higher cost" -->
| | Fledge | Rust |
|---|---:|---:|
| size | 1 | 2 |
""", encoding="utf-8")
charts.HERE = str(p.parent)
marks.mark_file(p)
charts.charts_in(p)
table = p.read_text(encoding="utf-8")
assert "🟢 **10**" in table and "🟢 **4**" in table and "🟢 **1**" in table
for chart, good in (("throughput", "higher"), ("speedup", "higher"), ("size", "lower")):
    svg = (p.parent / "charts" / (chart + ".svg")).read_text(encoding="utf-8")
    assert good + " is better" in svg
assert [r.higher for r in losses.scan(p)] == [True, True, False]
svg = charts.svg("GPU", [("one", {"A": 0.341, "B": 0.331})], ["A", "B"], " ms", "", False)
assert 'font-weight="600">0.341 ms' in svg
assert any("public" in p.parts for p in losses.default_files())
assert any(p.name == "compile.md" for p in losses.default_files())
assert losses.metric("Debug build, a new program, seconds", "fib", "") == ("Build", "s")
import json
points = list(losses.chart_rows(json.loads(Path("bench/summary.json").read_text(encoding="utf-8"))))
assert any(r.table == "interpreters / tokens" for r in points)
assert any(r.table == "public-awfy-compiled / time" and r.task == "Sieve" for r in points)
for name, count in (("rtt / p99", 8), ("rtt / process", 1), ("pipe / process", 5), ("pipe / wall", 5)):
    for suffix in ("", " (fast)"):
        assert len([r for r in points if r.table == name + suffix]) == count
assert all(not k.lower().startswith("fledge") for r in points for k in r.others)

# A partial update changes only the named columns and worker counts.
import summary
from unittest.mock import patch
sample = {"date": "2026-12-18 17:00", "load_before": 10, "load_after": 15,
          "again": ["Fledge release, Fledge fast, Go at 28: 2026-12-20 14:31, load 17.4"]}
dates, loads, newer = summary.parallel_dates(sample)
assert summary.date_span(dates) == "2026-12-18 – 2026-12-20" and max(loads) == 17.4
assert set(newer) == {(name, "28") for name in ("Fledge release", "Fledge fast", "Go")}
# The channel charts must match the measured rounds, including the sum of user and system CPU time.
report = summary.load("parallel/pipe-cpu.json")
g = summary.channel_group()
assert [col["id"] for col in g["languages"]] == ["fledge", "fledge-fast", "go", "rust", "c", "cpp"]
assert list(g["tests"]) == [f"pipe-{n}" for n in (1, 4, 8, 16, 28)]
for key, field in [("wall", "wall_ms"), ("process", "cpu_ms")]:
    for col in g["languages"]:
        assert g["metrics"][key]["series"][col["id"]] == [row["median"][col["name"]][field] for row in report["results"]]
report["results"][0]["median"]["Go"]["cpu_ms"] += 1
with patch.object(summary, "load", return_value=report):
    try:
        summary.channel_group()
    except ValueError as exc:
        assert "cpu_ms" in str(exc)
    else:
        raise AssertionError("incorrect CPU median passed")

for name in ("Rust", "C", "C++"):
    partial = summary.load("parallel/pipe-cpu.json")
    samples = partial["results"][-1]["samples"]
    samples.remove(next(s for s in samples if s["language"] == name and s["round"] == 1))
    with patch.object(summary, "load", return_value=partial):
        try:
            summary.channel_group()
        except ValueError as exc:
            assert f"incomplete series for pipe-28 {name}" in str(exc)
        else:
            raise AssertionError(f"missing channel sample accepted for {name}")

# The p99 chart excludes warm-ups and converts nanoseconds to microseconds once.
import statistics
data = summary.load("parallel/channel-latency.json")
latency = summary.latency_group()
assert len(latency["tests"]) == 8
for col in g["languages"]:
    samples = [r["results"][col["name"]] for r in data["rounds"][1:]]
    expected = [statistics.median(v["p99_ns"] for v in row) / 1000 for row in zip(*samples)]
    assert latency["metrics"]["p99"]["series"][col["id"]] == expected
    times = [sum(r["process"][col["name"]].values()) for r in data["rounds"][1:]]
    assert latency["process_ms"][col["id"]] == dict(min=min(times), median=statistics.median(times), max=max(times))
data["rounds"][0]["process"]["Go"]["user_ms"] = 1e6
with patch.object(summary, "load", return_value=data):
    assert summary.latency_group()["process_ms"] == latency["process_ms"]
for error in ("round", "median", "order", "unbalanced", "missing CPU", "negative CPU", "invalid CPU"):
    broken = summary.load("parallel/channel-latency.json")
    if error == "missing CPU":
        del broken["rounds"][2]["process"]["Rust"]
    elif error == "negative CPU":
        broken["rounds"][2]["process"]["Go"]["system_ms"] = -1
    elif error == "invalid CPU":
        broken["rounds"][1]["process"]["C"]["user_ms"] = float("nan")
    elif error == "round":
        broken["rounds"].pop()
    elif error == "median":
        broken["rows"][0]["median"]["Go"]["p99_ns"] += 1
    elif error == "order":
        broken["rounds"][1]["order"].pop()
    else:
        broken["rounds"][1]["order"] = broken["rounds"][2]["order"]
    with patch.object(summary, "load", return_value=broken):
        try:
            summary.latency_group()
        except ValueError:
            pass
        else:
            raise AssertionError(f"invalid channel data for {error} accepted")

# Every public result has one input class. Prefer the fastest variant for both time and memory.
groups = summary.public_groups()
assert len(groups) == 9
for group in groups:
    _, folder, mode = group["id"].split("-")
    data = summary.load(f"public/{folder}/results.json")
    # Rebuild each linked measurement from its individual launches.
    for t, test in group["tests"].items():
        info = data[t].get(mode + "_run", data[t])
        if folder == "hanabi" and t == "merkletrees" and info["date"].startswith("2026-12-18"):
            assert "individual frees" in " ".join(group["metrics"]["time"]["notes"])
        assert test["name"] == info[mode + "_label"]
        assert test["date"] == info.get(mode + "_date", info["date"])
        if "samples_file" not in info:
            assert "source" not in test
            continue
        path = Path("bench/public") / folder / info["samples_file"]
        assert test["source"] == path.as_posix()
        samples = [json.loads(line) for line in path.read_text().splitlines()]
        size = "full" if mode == "compiled" else "interp"
        rows = [r for r in samples if r["size"] == size]
        assert {r["column"] for r in rows} == set(data[t][mode])
        for col, result in data[t][mode].items():
            runs = [r for r in rows if r["column"] == col]
            assert all((r["suite"], r["task"], r["status"]) == (folder, t, "ok") for r in runs)
            assert [r["repeat"] for r in runs] == list(range(1, result["runs"] + 1))
            assert round(min(r["s"] for r in runs), 4) == result["s"]
            seconds = [r["s"] for r in runs]
            expected = dict(count=len(seconds), low=min(seconds), median=statistics.median(seconds), high=max(seconds))
            if "cpu_us" in runs[0]:
                expected["cpu_ms"] = statistics.median(r["cpu_us"] for r in runs) / 1000
                if col.startswith("Fledge "):
                    table = f'{group["id"]} / process ({col})'
                    point, = [r for r in points if r.table == table and r.task == t]
                    assert point.fledge == {col: expected["cpu_ms"]}
                    assert point.others == {name: sample["cpu_ms"] for name, sample in test["repeats"].items()
                                            if not name.startswith("Fledge ")}
            assert test["repeats"][col] == expected
            assert test["interleaved"] == info.get("interleaved", False)
            assert min(r["rss_kib"] for r in runs) / 1024 == result["mb"]
    assert group["languages"][0]["name"] == ("Fledge release" if mode == "compiled" else "Fledge interp")
    cpu_tasks = [t for t, test in group["tests"].items()
                 if any("cpu_ms" in x for x in test.get("repeats", {}).values())]
    cpu = group["metrics"].get("process")
    assert bool(cpu) == bool(cpu_tasks)
    if cpu:
        assert cpu["tests"] == cpu_tasks and cpu["unit"] == "ms"
        assert cpu["source"] == [group["tests"][t]["source"] for t in cpu_tasks]
        for col in group["languages"]:
            for index, t in enumerate(cpu_tasks):
                candidates = [s["cpu_ms"] for k, s in group["tests"][t]["repeats"].items()
                              if k.split(" #")[0] == col["name"]]
                assert cpu["series"].get(col["id"], [None]*len(cpu_tasks))[index] == min(candidates, default=None)
    for key, field in [("time", "s"), ("memory", "mb")]:
        m = group["metrics"][key]
        assert m["tests"] == [t for t, row in data.items() if row[mode]]
        for col in group["languages"]:
            for i, t in enumerate(m["tests"]):
                matches = [v for k, v in data[t][mode].items() if k.split(" #")[0] == col["name"]]
                if col["name"] == "Ruby" and not data[t].get("native"):
                    matches = []
                want = min(matches, key=lambda x: x["s"])[field] if matches else None
                assert m["series"][col["id"]][i] == want, (folder, mode, key, col, t)
sample = {"task": {"compiled": {"Fledge release": {"s": 2, "mb": 3, "runs": 1},
                                "Fledge fast": {"s": 1, "mb": 1, "runs": 1},
                                "Go #1": {"s": 3, "mb": 2, "runs": 1},
                                "Go #2": {"s": 2.01, "mb": 4, "runs": 1}},
                   "interp": {}, "date": "2026-12-18", "load_before": 2, "load_after": 3}}
with patch.object(summary, "load", return_value=sample), patch.object(summary, "final", return_value={}):
    metrics = summary.public_groups()[0]["metrics"]
    assert metrics["time"]["score"] == {"wins": 0, "ties": 1, "losses": 0}
    assert metrics["memory"]["series"]["go"] == [4] and metrics["memory"]["score"]["wins"] == 1

sample["task"]["compiled_run"] = {"date": "2026-12-20", "load_before": 7, "load_after": 8}
sample["task"]["interp"] = {"Fledge interp": {"s": 2, "mb": 3, "runs": 1}}
with patch.object(summary, "load", return_value=sample), patch.object(summary, "final", return_value={}):
    c, i = summary.public_groups()[:2]
    assert "2026-12-20, load 7–8" in c["suites"][0]["measured"]
    assert "2026-12-18, load 2–3" in i["suites"][0]["measured"]
    for key in ("time", "memory"):
        assert "Earlier interpreter results for task (2026-12-18)." in " ".join(i["metrics"][key]["notes"])
        assert "Earlier interpreter results" not in " ".join(c["metrics"][key]["notes"])

# The fastest program by elapsed time can be different from the one with the lowest median CPU.
sample["task"]["compiled_run"]["samples_file"] = "mock.jsonl"
fake = {k: {"count": 3, "cpu_ms": v}
        for k, v in [("Fledge release", 2), ("Fledge fast", 1), ("Go #1", 1.8), ("Go #2", 2.2)]}
with patch.object(summary, "load", return_value=sample), patch.object(summary, "final", return_value={}), \
        patch.object(summary, "repeat_times", return_value=fake):
    c, i = summary.public_groups()[:2]
    cpu = c["metrics"]["process"]
    assert cpu["series"] == {"fledge": [2], "fledge-fast": [1], "go": [1.8]}
    assert "2026-12-20, load 7–8, median of 3" in cpu["suites"][0]["measured"]
    assert "process" not in i["metrics"]

# A compiler comparison must preserve the interpreter row, including its measurement date.
from public import common as public_bench
# System load and clock corrections are independent. Check both dates on a partial rerun.
old = ("test interp", {"date": "2026-12-18 17:00"})
busy = ("test compiled", {"date": "2026-12-20 21:00", "under_load": True})
for records, clock, load in [([old], True, False), ([busy], False, True), ([busy, old], True, True)]:
    note = public_bench.measurement_note(records)
    assert ("December 18" in note) == clock and ("under load" in note) == load

from types import SimpleNamespace
import contextlib, io
suite = SimpleNamespace(OUT=sys.argv[1], HERE=sys.argv[1], TASKS={"test": {"full": [], "interp": []}},
                        LABEL_FULL=lambda t: t + " 100", LABEL_INTERP=lambda t: t + " 5",
                        COLUMNS={"C": public_bench.Column(lambda _: ["c"]),
                                 "Python": public_bench.Column(lambda _: ["python3"], kind="interp")}, REFERENCE=["C"])
path = Path(sys.argv[1]) / "results.json"
original = {"date": "2026-12-18", "interp": {"Python": {"s": 2}}, "compiled": {"C": {"s": 1}}}
path.write_text(json.dumps({"test": original}), encoding="utf-8")
with patch.object(public_bench, "run", return_value=(b"42", None)), \
        patch.object(public_bench.os, "getloadavg", return_value=(4, 0, 0), create=True), contextlib.redirect_stdout(io.StringIO()):
    with patch.object(public_bench, "timed", return_value=(0.5, 1296, b"42", 100)) as timed:
        public_bench.measure(suite, 1, ["test"], compiled_only=True)
    updated = json.loads(path.read_text(encoding="utf-8"))["test"]
    assert updated["compiled"]["C"]["mb"] == 1296 / 1024
    assert timed.call_count == 1 and updated["compiled"]["C"]["s"] == 0.5
    assert updated["date"] == original["date"] and updated["interp"] == original["interp"]
    assert updated["compiled_run"]["load_before"] == 4 and updated["compiled_run"]["native"]
    assert updated["compiled_run"]["compiled_label"] == "test 100"
    assert "interp_label" not in updated["compiled_run"]
    with patch.object(public_bench, "timed", return_value=(0.1, 2048, b"wrong", 100)):
        try:
            public_bench.measure(suite, 1, ["test"], compiled_only=True)
        except SystemExit as exc:
            assert "incomplete comparison" in str(exc)
        else:
            raise AssertionError("an incomplete comparison replaced a valid result")
        assert json.loads(path.read_text(encoding="utf-8"))["test"] == updated

    # A full rerun must keep both sets of rivals, even when the new compiler time is better.
    for outputs in [(b"42", b"wrong"), (b"wrong", b"42")]:
        with patch.object(public_bench, "timed", side_effect=[(0.1, 2048, out, 100) for out in outputs]):
            try:
                public_bench.measure(suite, 1, ["test"])
            except SystemExit as exc:
                assert "incomplete comparison" in str(exc)
            else:
                raise AssertionError("a failed rival disappeared on a full rerun")
            assert json.loads(path.read_text(encoding="utf-8"))["test"] == updated

    # Optional raw samples preserve order, slow repeats and rejected answers. The report still takes both minima.
    suite.NAME = "fixture"
    log = path.with_name("samples.jsonl")
    trials = [(0.512345, 3072, b"42", 12000), (0.9, 2048, b"42", 7000), (0.6, 4096, b"42", 23000)]
    with patch.dict(public_bench.os.environ, BENCH_PUBLIC_SAMPLES=str(log)), \
            patch.object(sys, "argv", ["bench.py", "measure", "--compiled-only", "3", "test"]), \
            patch.object(public_bench, "timed", side_effect=trials):
        public_bench.main(suite, "fixture")
    assert [json.loads(line) for line in log.read_text().splitlines()] == [
        dict(suite="fixture", task="test", column="C", size="full", repeat=i, status="ok", s=t, rss_kib=kb, cpu_us=cpu, load=4)
        for i, (t, kb, _, cpu) in enumerate(trials, 1)]
    updated = json.loads(path.read_text())["test"]
    assert updated["compiled"] == {"C": {"s": 0.5123, "mb": 2.0, "runs": 3}}
    assert updated["interp"] == original["interp"] and "samples" not in updated
    sample_rows = list(map(json.loads, log.read_text().splitlines()))
    def read_times(rows):
        lines = "".join(json.dumps(r) + "\n" for r in rows)
        with patch("builtins.open", return_value=io.StringIO(lines)):
            return summary.repeat_times("fixture", "test", "compiled", "samples.jsonl", updated["compiled"])
    assert read_times(sample_rows)["C"]["cpu_ms"] == 12
    # 1296 vs 1280 KiB is a tie. Rounding to 1.3 vs 1.2 MiB would make it a loss.
    small = {"Fledge": {"mb": 1296 / 1024}, "C": {"mb": 1280 / 1024}, "Go": {"mb": 4}}
    table = public_bench.table([("tiny", small)], list(small), "mb")
    assert table.count(marks.BEST) == 2 and "1.265625" in table and "1.25" in table
    for invalid in [2049, 0, -1, True, None, "2048"]:
        broken = [r.copy() for r in sample_rows]
        broken[1]["rss_kib"] = invalid
        try:
            read_times(broken)
        except ValueError:
            pass
        else:
            raise AssertionError(f"invalid or changed RSS accepted: {invalid}")
    for invalid in [None, -1, 0, float("nan"), True, "2", "missing"]:
        broken = [r.copy() for r in sample_rows]
        if invalid == "missing":
            del broken[0]["cpu_us"]
        else:
            broken[1]["cpu_us"] = invalid
        try:
            read_times(broken)
        except ValueError as exc:
            assert "process CPU" in str(exc)
        else:
            raise AssertionError(f"invalid CPU sample accepted: {invalid}")
    for last, status in [(None, "failed"), ((0.4, 1024, b"bad", 200), "wrong output")]:
        raw = io.StringIO()
        with patch.object(public_bench, "timed", side_effect=[trials[0], last]):
            try:
                public_bench.measure(suite, 3, ["test"], compiled_only=True, samples=raw)
            except SystemExit as exc:
                assert "incomplete comparison" in str(exc)
            else:
                raise AssertionError("a failed run passed with logging enabled")
        first, second = map(json.loads, raw.getvalue().splitlines())
        assert first["status"] == "ok" and second["status"] == status and second["repeat"] == 2
        assert second["s"] == (last[0] if last else None)
        assert json.loads(path.read_text())["test"] == updated

    # A slow column stops independently. A later bad answer removes the whole column.
    assert list(public_bench.schedule(["a", "b"], 2, False)) == [("a", 0), ("a", 1), ("b", 0), ("b", 1)]
    raw = io.StringIO()
    slow = (5, 2048, b"42", 200)
    fast = (1, 1024, b"42", 100)
    with patch.object(public_bench, "timed", side_effect=[slow, fast, fast, slow, fast, slow, fast]):
        public_bench.measure(suite, 4, ["test"], samples=raw, interleave=True)
    paired = json.loads(path.read_text())["test"]
    assert paired["interleaved"] and paired["compiled"]["C"]["runs"] == 3 and paired["interp"]["Python"]["runs"] == 4
    pairs = [(r["column"], r["repeat"]) for r in map(json.loads, raw.getvalue().splitlines())]
    assert pairs == [("C", 1), ("Python", 1), ("Python", 2), ("C", 2), ("Python", 3), ("C", 3), ("Python", 4)]
    with patch.object(public_bench, "timed", side_effect=[fast, fast, (1, 1024, b"bad", 100), fast]):
        try:
            public_bench.measure(suite, 2, ["test"], interleave=True)
        except SystemExit as exc:
            assert "incomplete comparison" in str(exc)
        else:
            raise AssertionError("an invalid second sample survived an interleaved comparison")
        assert json.loads(path.read_text())["test"] == paired

# Discard every first launch and check even slower samples before reporting an embedded workload.
from embed import run
from unittest.mock import patch
from types import SimpleNamespace
from samples import record, checked_times, paired_medians
order = []
def paired(command):
    order.append(command)
    return (999 if len(order) <= 2 else len(order)), "answer"
assert paired_medians(paired, {"a": 1, "b": 2}, 2) == {"a": 4.5, "b": 4.5}
assert order == [1, 2, 2, 1, 1, 2]
runs = iter([(99, "same"), (1, "wrong"), (2, "same")])
try:
    paired_medians(lambda _: next(runs), {"x": []}, 2)
except ValueError:
    pass
else:
    raise AssertionError("an intermediate mismatched result was lost")
seen = {}
record(seen, "test", b"match", "sample")
record(seen, "test", b"match", "sample")
try:
    record(seen, "test", b"changed", "sample")
except ValueError:
    pass
else:
    raise AssertionError("an earlier output was lost")
runs = iter([(99, 2, 0.1, "same"), (1, 2, 0.2, "same"), (2, 2, 0.3, "same")])
assert checked_times(lambda _: next(runs), "fake", "same", 2) == [1, 2]
runs = iter([(99, 2, 0.1, "same"), (1, 2, 0.2, "wrong"), (2, 2, 0.3, "same")])
try:
    checked_times(lambda _: next(runs), "fake", "same", 2)
except ValueError:
    pass
else:
    raise AssertionError("a wrong output was timed")
# Only the first launch is discarded. A failed rerun cannot keep the old sample.
from parallel import bench as parallel
# CPU is the median of each run's user + system, even when those components peak in different rounds.
from parallel import pipe_cpu
assert tuple(col["name"] for col in summary.channel_group()["languages"]) == pipe_cpu.COLUMNS
commands = {k: [k] for k in pipe_cpu.COLUMNS}
width = len(commands)
seen = []
def pipe_time(command, env):
    assert command[1] == "2000000" and env["THREADS"] == env["FLEDGE_THREADS"] == env["GOMAXPROCS"] == "4"
    i = len(seen) // width
    seen.append(command[0])
    user, system = [(999, 999), (1, 10), (2, 1), (12, 2)][i]
    return b"4294963218502592", dict(wall_ms=[999, 3, 5, 1][i], cpu_ms=user+system, user_ms=user, system_ms=system)
with patch.object(pipe_cpu, "timed", side_effect=pipe_time):
    row = pipe_cpu.measure(commands, 4, 3)
for i in range(4):
    assert seen[i*width:(i+1)*width] == list(pipe_cpu.COLUMNS[i:] + pipe_cpu.COLUMNS[:i])
assert len(row["samples"]) == 4 * width
for values in row["median"].values():
    assert values == dict(wall_ms=3, cpu_ms=11, user_ms=2, system_ms=2)
assert all(not any(d.values()) for d in row["vs_go"].values())
seen.clear()
def mixed_pipe(command, env):
    i = len(seen) // width
    seen.append(command[0])
    wall, cpu = {
        "Fledge release": [(1, 1), (3, 5), (5, 3), (3, 3)],
        "Fledge fast": [(1, 1), (4, 4), (5, 6), (7, 8)],
        "Go": [(9, 9), (4, 4), (4, 4), (4, 4)],
    }.get(command[0], [(5, 5)] * 4)[i]
    return b"4294963218502592", dict(wall_ms=wall, cpu_ms=cpu, user_ms=cpu, system_ms=0)
with patch.object(pipe_cpu, "timed", side_effect=mixed_pipe):
    diffs = pipe_cpu.measure(commands, 4, 3)["vs_go"]
assert diffs == {
    "Fledge release": dict(wall_delta_ms=-1, cpu_delta_ms=-1, wall_wins=2, cpu_wins=2, both_wins=1),
    "Fledge fast": dict(wall_delta_ms=1, cpu_delta_ms=2, wall_wins=0, cpu_wins=0, both_wins=0),
}
for bad_round in (0, 1, 2):
    seen.clear()
    def wrong_pipe(command, env):
        answer, times = pipe_time(command, env)
        return (b"incorrect" if len(seen) == width*bad_round + 2 else answer), times
    try:
        with patch.object(pipe_cpu, "timed", side_effect=wrong_pipe):
            pipe_cpu.measure(commands, 4, 3)
    except ValueError as exc:
        assert "incorrect" in str(exc)
    else:
        raise AssertionError("an incorrect pipe sample was accepted")
from contextlib import redirect_stdout
import io
built = {"C": (["test"], "source.c")}
with patch.object(parallel, "HERE", sys.argv[1]), patch.object(parallel, "prepare", return_value=built), \
        patch.object(parallel.os, "getloadavg", return_value=(0, 0, 0), create=True), redirect_stdout(io.StringIO()):
    good = lambda n: (n, n, b"answer", None)
    with patch.object(parallel, "once", side_effect=[good(1), good(2), good(3), good(4), good(5)]):
        parallel.measure("psum", "compiled", 2, [1, 4], [])
    path = Path(sys.argv[1]) / "results" / "psum.json"
    assert json.loads(path.read_text())["compiled"]["C"]["s"] == {"1": 2, "4": 4}
    with patch.object(parallel, "once", side_effect=[good(1), (None, None, None, "failed")]):
        parallel.measure("psum", "compiled", 1, [1], [])
    row = json.loads(path.read_text())["compiled"]["C"]
    assert row["s"] == row["mb"] == {"4": 4}

def sample(check, ms):
    return SimpleNamespace(stdout=json.dumps(dict(ms=ms, load_ms=0, check=check)))
engines = {"Fledge interp": ["a"], "Lua": ["b"]}
run.WORK = [("events", "test")]
samples = [sample(0, 0), sample(0, 0), sample(1, 1), sample(1, 2), sample(1, 3), sample(1, 4)]
with patch.object(run.subprocess, "run", side_effect=samples) as calls:
    result = run.measure(engines, 2)
    assert [c.args[0][-1] for c in calls.call_args_list] == ["load", "load"] + ["events"] * 4
    assert [t for t, _ in result["events", "Fledge interp"]] == [1, 4]
with patch.object(run.subprocess, "run", side_effect=samples[:-1] + [sample(2, 4)]):
    try:
        run.measure(engines, 2)
    except ValueError as e:
        assert "events run 2" in str(e)
    else:
        raise AssertionError("an incorrect sample was accepted")
PY
for f in bench/flagship/repair.py bench/zero/repair/repair.py; do
    python3 $f --check || { echo "FAIL $f --check"; bad=1; }
done
[ $bad = 0 ] && echo "bench: ok"
exit $bad
