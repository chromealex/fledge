#!/usr/bin/env python3
"""TechEmpower Framework Benchmarks test types, run locally: json, plaintext, db, queries, fortunes, updates.

Servers: Fledge (fdg/server.fdg, release and fast builds) and axum (Rust, programs/axum unchanged: its `axum`
binary for json and plaintext, `axum-pg` for the database tests, as in its benchmark_config.json; database
from POSTGRES_URL with its pool size 56). may-minihttp (programs/may-minihttp) panics at start on macOS arm64
(generator 0.8.5, yield_.rs:127), so it is built by `bench.py may` only. Database: a private
PostgreSQL 17 (tools/pg.sh) with the suite's hello_world data. Load: wrk as in the suite's toolset/wrk scripts,
one concurrency level per test. Nothing here is a TechEmpower submission.

Every column runs as two processes, one for json and plaintext and one for the database tests (axum's two
binaries); its memory is the larger of the two after its tests.

Usage: bench.py verify | measure [RUNS] | memory [RUNS] | tables
"""
import json, os, re, shutil, socket, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
OUT = os.path.join(ROOT, "target", "public-techempower")
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
sys.path.insert(0, os.path.join(ROOT, "bench"))
import builds as built  # noqa: E402
from marks import mark_row  # noqa: E402

# test -> (path, connections, pipeline depth); the suite: 15 s per level, concurrency 16..512, queries 1..20,
# plaintext 256..16384 connections with 16 pipelined requests. Here one level each, 10 s, 8 wrk threads.
TESTS = {
    "json": ("/json", 256, 1),
    "plaintext": ("/plaintext", 1024, 16),
    "db": ("/db", 256, 1),
    "queries": ("/queries?{q}=20", 256, 1),
    "fortunes": ("/fortunes", 256, 1),
    "updates": ("/updates?{q}=20", 256, 1),
}
SECONDS = 10
COLS = ["Fledge release", "Fledge fast", "axum (Rust)"]
OTHER = "axum (Rust)"
DBTESTS = {"db", "queries", "fortunes", "updates"}


def sh(cmd, **kw):
    r = subprocess.run(cmd, capture_output=True, text=True, **kw)
    if r.returncode:
        sys.exit(f"failed: {cmd}\n{r.stdout[-2000:]}{r.stderr[-2000:]}")
    return r.stdout


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    return p


def db_url():
    return sh([os.path.join(HERE, "tools", "pg.sh"), "start"]).strip()


def make(cmd, **kw):
    """builds, unless bench/final.sh has built all of it before"""
    return "" if built.sealed(OUT) else sh(cmd, **kw)


def cargo(name, bins):
    """a copy of programs/<name> under target/, built; gives its target/release folder"""
    d = os.path.join(OUT, name)
    shutil.copytree(os.path.join(HERE, "programs", name), d, dirs_exist_ok=True)
    return d, [a for b in bins for a in ("--bin", b)]


def builds():
    """column -> [(command with {port} and {db}, fixed port or None, query parameter, tests)]"""
    os.makedirs(OUT, exist_ok=True)
    out = {}
    for col, flags in (("Fledge release", ["--release", "--native"]), ("Fledge fast", [])):
        b = os.path.join(OUT, "server-" + ("release" if flags else "fast"))
        make([FLEDGE, "build", *flags, os.path.join(HERE, "fdg", "server.fdg"), "-o", b])
        # one process for json and plaintext, another for the database tests, as axum's two binaries
        out[col] = [([b, "{port}", "{db}"], None, "queries", {"json", "plaintext"}),
                    ([b, "{port}", "{db}"], None, "queries", DBTESTS)]
    d, bins = cargo("axum", ["axum", "axum-pg"])
    make(["cargo", "build", "--release", "-q", *bins], cwd=d, env=dict(os.environ, RUSTFLAGS="-C target-cpu=native"))
    rel = os.path.join(d, "target", "release")
    out["axum (Rust)"] = [
        ([os.path.join(rel, "axum")], 8000, "q", {"json", "plaintext"}),
        (["env", "POSTGRES_URL={db}", "POSTGRES_MIN_POOL_SIZE=56", "POSTGRES_MAX_POOL_SIZE=56",
          os.path.join(rel, "axum-pg")], 8000, "q", DBTESTS)]
    return out


def may():
    """may-minihttp: a copy whose database host (tfb-database) and port (8080) point at the local ones"""
    d, _ = cargo("may-minihttp", [])
    main = os.path.join(d, "src", "main.rs")
    src = open(main).read()
    src = src.replace("@tfb-database/", "@127.0.0.1:54330/").replace('"0.0.0.0:8080"', 'std::env::var("PORT").unwrap().as_str()')
    open(main, "w").write(src)
    sh(["cargo", "build", "--release", "-q"], cwd=d, env=dict(os.environ, RUSTFLAGS="-C target-cpu=native"))
    p, port = start(["env", "PORT=127.0.0.1:{port}", os.path.join(d, "target", "release", "may-minihttp")], db_url())
    p.terminate()


def start(cmd, db, port=None):
    port = port or free_port()
    p = subprocess.Popen([c.replace("{port}", str(port)).replace("{db}", db) for c in cmd],
                         stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    for _ in range(200):
        try:
            socket.create_connection(("127.0.0.1", port), timeout=1).close()
            return p, port
        except OSError:
            if p.poll() is not None:
                sys.exit(f"server ended: {cmd}\n{p.stderr.read().decode()[-2000:]}")
            time.sleep(0.05)
    sys.exit(f"server did not start: {cmd}")


def get(port, path):
    import urllib.request
    with urllib.request.urlopen(f"http://127.0.0.1:{port}{path}", timeout=10) as r:
        return r.status, dict((k.lower(), v) for k, v in r.headers.items()), r.read().decode()


def check(port, q="queries", tests=frozenset(TESTS)):
    """the suite's requirements of each test type (toolset/test_types), in short; returns the problems"""
    bad = []
    if "json" in tests:
        bad += check_plain(port)
    if "db" in tests:
        bad += check_db(port, q)
    return bad


def check_plain(port):
    bad = []
    s, h, b = get(port, "/json")
    if s != 200 or json.loads(b) != {"message": "Hello, World!"} or "application/json" not in h.get("content-type", ""):
        bad.append(f"json: {s} {b[:80]}")
    s, h, b = get(port, "/plaintext")
    if s != 200 or b != "Hello, World!" or "text/plain" not in h.get("content-type", ""):
        bad.append(f"plaintext: {s} {b[:80]}")
    if "date" not in h or "server" not in h:
        bad.append("headers Date and Server are required")
    return bad


def check_db(port, q):
    bad = []
    for path, n in (("/db", None), ("/queries?{q}=20", 20), ("/queries?{q}=0", 1), ("/queries?{q}=x", 1),
                    ("/queries?{q}=600", 500), ("/updates?{q}=5", 5)):
        s, h, b = get(port, path.replace("{q}", q))
        try:
            v = json.loads(b)
            rows = [v] if n is None else v
            ok = s == 200 and len(rows) == (n or 1) and all(set(map(str.lower, r)) == {"id", "randomnumber"} and
                                                           1 <= r["id"] <= 10000 for r in rows)
        except (ValueError, KeyError, TypeError):
            ok = False
        if not ok:
            bad.append(f"{path}: {s} {b[:80]}")
    s, h, b = get(port, "/fortunes")
    rows = re.findall(r"<tr><td>(\d+)</td><td>(.*?)</td></tr>", b)
    if s != 200 or len(rows) != 13 or "&lt;script&gt;" not in b or "フレームワークのベンチマーク" not in b or \
            [m for _, m in rows] != sorted(m for _, m in rows) or "text/html" not in h.get("content-type", ""):
        bad.append(f"fortunes: {s} {len(rows)} rows")
    if "date" not in h or "server" not in h:
        bad.append("headers Date and Server are required")
    return bad


def rss_mb(pid):
    out = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    return round(int(out) / 1024, 1) if out else None


def wrk(port, path, conns, depth):
    cmd = ["wrk", "-H", "Host: localhost", "-H", "Accept: */*", "-H", "Connection: keep-alive", "--latency",
           "-d", f"{SECONDS}s", "-c", str(conns), "--timeout", "8", "-t", "8"]
    if depth > 1:
        cmd += ["-s", os.path.join(HERE, "suite", "pipeline.lua")]
    cmd.append(f"http://127.0.0.1:{port}{path}")
    if depth > 1:
        cmd += ["--", str(depth)]
    out = sh(cmd)
    rps = float(re.search(r"Requests/sec:\s+([\d.]+)", out).group(1))
    errs = re.search(r"Non-2xx or 3xx responses: (\d+)", out)
    return rps, int(errs.group(1)) if errs else 0


def verify():
    db = db_url()
    ok = True
    for col, servers in builds().items():
        bad = []
        for cmd, fixed, q, tests in servers:
            p, port = start(cmd, db, fixed)
            try:
                bad += check(port, q, tests)
            finally:
                p.terminate()
                p.wait()
        print(("ok " if not bad else "FAIL ") + col, "; ".join(bad))
        ok = ok and not bad
    return ok


def measure(runs):
    db = db_url()
    res = {"date": time.strftime("%Y-%m-%d %H:%M"), "load_before": round(os.getloadavg()[0], 1), "runs": runs,
           "seconds": SECONDS, "rps": {}, "mb": {}, "errors": {}}
    for col, servers in builds().items():
        for cmd, fixed, q, tests in servers:
            p, port = start(cmd, db, fixed)
            try:
                if check(port, q, tests):
                    sys.exit(f"{col} fails the checks")
                for t, (path, conns, depth) in TESTS.items():
                    if t not in tests:
                        continue
                    path = path.replace("{q}", q)
                    wrk(port, path, 8, 1)  # primer, as the suite's scripts
                    best = 0.0
                    for _ in range(runs):
                        rps, errs = wrk(port, path, conns, depth)
                        best = max(best, rps)
                        res["errors"].setdefault(t, {})[col] = res["errors"].get(t, {}).get(col, 0) + errs
                    res["rps"].setdefault(t, {})[col] = round(best)
                    print(t, col, round(best), flush=True)
                mb = rss_mb(p.pid)
                res["mb"][col] = max(res["mb"].get(col) or 0, mb or 0)
            finally:
                p.terminate()
                p.wait()
    res["load_after"] = round(os.getloadavg()[0], 1)
    json.dump(res, open(os.path.join(HERE, "results.json"), "w"), indent=1)


def memory(runs):
    """memory only, requests a second kept: each run starts every server, gives it one wrk run of each of its
    tests and reads its RSS; a column's figure is the median over the runs of its larger process"""
    db = db_url()
    res = json.load(open(os.path.join(HERE, "results.json")))
    load = round(os.getloadavg()[0], 1)
    seen = {}
    for _ in range(runs):
        for col, servers in builds().items():
            top = 0.0
            for cmd, fixed, q, tests in servers:
                p, port = start(cmd, db, fixed)
                try:
                    if check(port, q, tests):
                        sys.exit(f"{col} fails the checks")
                    for t, (path, conns, depth) in TESTS.items():
                        if t in tests:
                            wrk(port, path.replace("{q}", q), conns, depth)
                    top = max(top, rss_mb(p.pid) or 0)
                finally:
                    p.terminate()
                    p.wait()
            seen.setdefault(col, []).append(top)
            print(col, top, flush=True)
    res["mb"] = {c: sorted(v)[len(v) // 2] for c, v in seen.items()}
    res["mb_runs"] = seen
    res["mb_note"] = (f"{time.strftime('%Y-%m-%d %H:%M')}, median of {runs}, "
                      f"load {load}-{round(os.getloadavg()[0], 1)}")
    json.dump(res, open(os.path.join(HERE, "results.json"), "w"), indent=1)


def tables():
    res = json.load(open(os.path.join(HERE, "results.json")))
    cap = f"M3 Ultra, {res['date'][:10]}, wrk {res['seconds']} s, best of {res['runs']}, load {res['load_before']}-{res['load_after']}"
    rows = ["| test | " + " | ".join(COLS) + " |", "|---|" + "---:|" * len(COLS)]
    summary = {"win": [], "tie": [], "loss": []}
    for t in TESTS:
        v = res["rps"][t]
        rows.append(f"| {t} | " + " | ".join(mark_row([f"{v[c]:,}" if c in v else "–" for c in COLS], True)) + " |")
        f, other = v["Fledge release"], v[OTHER]
        k = "tie" if abs(f - other) <= 0.03 * max(f, other) else ("win" if f > other else "loss")
        summary[k].append(f"{t} ({f:,} vs {other:,} req/s)")
    mem = ["| | " + " | ".join(COLS) + " |", "|---|" + "---:|" * len(COLS),
           "| memory after the tests, MB (larger of its two processes) | " + " | ".join(mark_row([str(res["mb"].get(c, "–")) for c in COLS])) + " |"]
    errs = {t: {c: n for c, n in v.items() if n} for t, v in res["errors"].items()}
    errs = {t: v for t, v in errs.items() if v}
    text = (f'### requests per second\n\n<!-- chart: public-techempower-rps unit=" req/s" title="TechEmpower test types, '
            f'local run: requests per second" caption="{cap}" -->\n\n<!-- higher is better -->\n' + "\n".join(rows) +
            "\n\n### server memory\n\n" + "\n".join(mem) + "\n\n" +
            (f"Memory: {res['mb_note']}; every column as two processes, json and plaintext in one, the database "
             "tests in the other.\n\n" if "mb_note" in res else "") +
            (f"Non-2xx answers during the runs: {json.dumps(errs)}\n\n" if errs else "No non-2xx answers during the runs.\n\n") +
            f"System load: {res['load_before']} before, {res['load_after']} after.\n")
    readme = os.path.join(HERE, "README.md")
    r = open(readme).read()
    a, b = r.index("<!-- results -->") + len("<!-- results -->"), r.index("<!-- /results -->")
    open(readme, "w").write(r[:a] + "\n\n" + text + "\n" + r[b:])
    subprocess.run([sys.executable, os.path.join(ROOT, "bench", "marks.py"), readme], check=True)
    subprocess.run([sys.executable, os.path.join(ROOT, "bench", "charts.py"), readme], check=True)
    json.dump({"rps": summary}, open(os.path.join(HERE, "summary.json"), "w"), indent=1)
    print({k: len(v) for k, v in summary.items()}, "losses:", "; ".join(summary["loss"]))


if __name__ == "__main__":
    a = sys.argv[1:]
    if a and a[0] == "verify":
        sys.exit(0 if verify() else 1)
    elif a and a[0] == "build":
        builds()
        built.seal(OUT)
    elif a and a[0] == "measure":
        measure(int(a[1]) if len(a) > 1 else 5)
    elif a and a[0] == "memory":
        memory(int(a[1]) if len(a) > 1 else 3)
    elif a and a[0] == "may":
        may()
    elif a and a[0] == "tables":
        tables()
    else:
        print(__doc__)
