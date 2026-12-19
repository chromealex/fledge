"""The http workload of bench.py: a server with THREADS worker threads answering `GET /` with `Hello, World!`
(text/plain, HTTP/1.1 keep-alive), loaded by wrk; requests per second at each thread count.

bench.py measure http --table compiled|scripting [--runs 1] [--threads 1,4,8,16,28] [--lang L...] calls measure().
Each column and thread count: build (once), start the server (`SERVER PORT`, env bench.env_for(t)) on a free port,
check its answer, warm up 1 s, load it for SECONDS s, record requests/s (best of runs) and the peak resident size
of the server and its child processes (sampled with ps during the load), stop it.
Load: LOADERS wrk processes at once, 2 threads each, CONNS connections in all (as bench/modules/http), so that one
wrk is not the limit; they share the 28 cores with the server (8 wrk threads at most).
Environment: HTTP_BENCH_SECONDS (default 5) and HTTP_BENCH_WARMUP (default 1) for quick functional runs;
FLEDGE_BIN to use another fledge binary than target/release/fledge.
"""
import json, os, re, shutil, signal, socket, subprocess, sys, tempfile, time, urllib.request

import bench
import builds

HERE = os.path.join(bench.HERE, "http")
OUT = bench.OUT
FLEDGE = os.environ.get("FLEDGE_BIN", bench.FLEDGE)
WRK = shutil.which("wrk") or "/opt/homebrew/bin/wrk"
LOADERS, CONNS = 4, 64
SECONDS = float(os.environ.get("HTTP_BENCH_SECONDS", 5))
WARMUP = float(os.environ.get("HTTP_BENCH_WARMUP", 1))
# columns without a server, and why
NA = {"C++": "no HTTP server without new dependencies (Boost.Beast, Drogon not installed)",
      "Kotlin": "Ktor needs downloads", "Swift": "SwiftNIO / Vapor need downloads",
      "Fledge interp": "the interpreter cannot give a Fledge function to C (http.serve)",
      "Lua": "no HTTP server in Lua's standard library (luasocket not installed)"}


def h(p):
    return os.path.join(HERE, p)


def recipe(col, t):
    """(build commands, server command with {port}, source) of a column, or None"""
    exe = os.path.join(OUT, "http." + re.sub(r"[^a-z+#]", "", col.lower()))
    if col in ("Fledge release", "Fledge fast"):
        flags = ["--release", "--native"] if col == "Fledge release" else []
        return [[FLEDGE, "build", *flags, h("server.fdg"), "-o", exe]], [exe, "{port}"], h("server.fdg")
    if col == "Fledge run":
        return [], [FLEDGE, "run", h("server.fdg"), "{port}"], h("server.fdg")
    if col == "C":
        return [["clang", "-O3", "-mcpu=native", h("server.c"), "-o", exe, "-lpthread"]], [exe, "{port}"], h("server.c")
    if col == "Rust":
        target = os.path.join(OUT, "cargo-http")
        return [["cargo", "build", "--release", "-q", "--manifest-path", h("rust/Cargo.toml"), "--target-dir", target]], \
            [os.path.join(target, "release", "server"), "{port}"], h("rust/src/server.rs")
    if col == "Go":
        return [["go", "build", "-o", exe, h("server.go")]], [exe, "{port}"], h("server.go")
    if col == "Java":
        d = exe + ".classes"
        return [[os.path.join(bench.JAVA, "javac"), "-proc:none", "-d", d, h("Server.java")]], \
            [os.path.join(bench.JAVA, "java"), f"-XX:ActiveProcessorCount={t}", "-cp", d, "Server", "{port}"], h("Server.java")
    if col == "C#":
        art = os.path.join(OUT, "http-csharp")
        return [["dotnet", "build", h("csharp"), "-c", "Release", "--artifacts-path", art, "--nologo", "-v", "q"]], \
            [os.path.join(art, "bin", "Server", "release", "server"), "{port}"], h("csharp/Program.cs")
    if col == "Zig":
        return [["zig", "build-exe", "-OReleaseFast", f"-femit-bin={exe}", h("server.zig"), "--cache-dir",
                 os.path.join(OUT, "zig-cache"), "--global-cache-dir", os.path.join(OUT, "zig-global")]], [exe, "{port}"], h("server.zig")
    if col == "Node.js":
        return [], ["node", h("server.mjs"), "{port}"], h("server.mjs")
    if col == "Bun":
        return [], ["bun", h("server.bun.js"), "{port}"], h("server.bun.js")
    if col == "Python":
        return [], [bench.PYTHON, h("server.py"), "{port}"], h("server.py")
    if col == "PHP":
        return [], ["php", h("server.php"), "{port}"], h("server.php")
    return None


def build(cols):
    """{col: source} of the columns that build"""
    have = {}
    for col in cols:
        r = recipe(col, 28)
        if r is None:
            print(f"http {col}: n/a ({NA.get(col, 'no server')})", flush=True)
            continue
        ok = True
        for b in [] if builds.sealed(OUT) else r[0]:
            try:
                p = subprocess.run(b, capture_output=True, text=True, cwd=bench.HERE)
                fail = (p.stdout + p.stderr)[-1500:] if p.returncode else None
            except FileNotFoundError as e:
                fail = str(e)
            if fail:
                print(f"BUILD FAILED http {col}: {' '.join(b)}\n{fail}", flush=True)
                ok = False
                break
        if ok and not (os.path.exists(r[1][0]) or shutil.which(r[1][0])):
            print(f"http {col}: {r[1][0]} not found", flush=True)
            ok = False
        if ok:
            have[col] = r[2]
    return have


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    return p


def tree(pid):
    """[(pid, rss KB)] of the process and its descendants"""
    out = subprocess.run(["ps", "-A", "-o", "pid=,ppid=,rss="], capture_output=True, text=True).stdout.split("\n")
    procs = [tuple(map(int, l.split())) for l in out if l.strip()]
    keep = {pid}
    for _ in range(4):
        keep |= {p for p, pp, _ in procs if pp in keep}
    return [(p, r) for p, _, r in procs if p in keep]


def stop(proc):
    pids = [p for p, _ in tree(proc.pid)]
    for p in reversed(pids):
        try:
            os.kill(p, signal.SIGKILL)
        except ProcessLookupError:
            pass
    proc.wait()


def ready(port, proc, timeout=30):
    """wait for the port, then check the answer: None when right, else what is wrong"""
    end = time.time() + timeout
    while time.time() < end:
        if proc.poll() is not None:
            return f"exited with {proc.returncode}"
        try:
            r = urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=5)
            body, kind = r.read(), r.headers.get("Content-Type", "")
            if body != b"Hello, World!" or not kind.startswith("text/plain"):
                return f"wrong answer {body[:80]!r} {kind!r}"
            return None
        except OSError:
            time.sleep(0.1)
    return "did not start"


def load(port, seconds, pid=None):
    """LOADERS wrk processes at once: requests/s summed, peak RSS of the server tree in MB (sampled), warnings"""
    url = f"http://127.0.0.1:{port}/"
    ps = [subprocess.Popen([WRK, "-t", "2", "-c", str(CONNS // LOADERS), "-d", f"{seconds:g}s", url],
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) for _ in range(LOADERS)]
    peak = 0
    while pid and any(p.poll() is None for p in ps):
        peak = max(peak, sum(r for _, r in tree(pid)))
        time.sleep(0.25)
    outs = [p.communicate()[0] for p in ps]
    rps, warn = 0.0, []
    for o in outs:
        m = re.search(r"Requests/sec:\s+([\d.]+)", o)
        rps += float(m.group(1)) if m else 0
        bad = re.search(r"Non-2xx or 3xx responses: (\d+)", o)
        errs = re.search(r"Socket errors: connect (\d+), read (\d+), write (\d+), timeout (\d+)", o)
        if bad or errs:
            warn.append((bad or errs).group(0))
    return rps, peak / 1024, warn


def run(cmd, t):
    """(requests/s, peak MB) of one run, or (None, error)"""
    port = free_port()
    log = tempfile.TemporaryFile()
    proc = subprocess.Popen([x.replace("{port}", str(port)) for x in cmd], stdout=log, stderr=log,
                            env=bench.env_for(t), start_new_session=True)
    try:
        err = ready(port, proc)
        if err:
            log.seek(0)
            return None, f"{err}: {log.read()[-1500:].decode(errors='replace')}"
        if WARMUP:
            load(port, WARMUP)
        rps, mb, warn = load(port, SECONDS, proc.pid)
        if warn:
            print(f"  warning threads={t}: {'; '.join(warn)}", flush=True)
        return rps, mb
    finally:
        stop(proc)
        log.close()


def measure(table, runs, threads, only):
    cols = bench.columns(table, only)
    built = build(cols)
    path = os.path.join(bench.HERE, "results", "http.json")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    res = json.load(open(path)) if os.path.exists(path) else {}
    r = res.setdefault(table, {})
    meta = {"date": time.strftime("%Y-%m-%d %H:%M"), "load_before": round(os.getloadavg()[0], 1), "runs": runs,
            "args": [f"{LOADERS} wrk x 2 threads, {CONNS} connections, {SECONDS:g} s after {WARMUP:g} s warm-up"],
            "input": None}
    for col, src in built.items():
        r.setdefault(col, {"s": {}, "mb": {}, "src": None})["src"] = os.path.relpath(src, bench.ROOT)
    for t in threads:
        best = {}
        for _ in range(runs):  # columns interleaved, best of runs
            for col in built:
                if col in best and best[col] is None:
                    continue
                rps, mb = run(recipe(col, t)[1], t)
                if rps is None:
                    print(f"FAILED http {col} threads={t}: {mb}", flush=True)
                    best[col] = None
                    continue
                b = best.get(col)
                best[col] = (rps, mb) if b is None or rps > b[0] else b  # memory of the best run
        for col, b in best.items():
            if b:
                r[col]["s"][str(t)] = round(b[0], 1)
                r[col]["mb"][str(t)] = round(b[1], 1)
        print(f"http {table} threads={t}: " + ", ".join(f"{c} {b[0]:,.0f}/s {b[1]:.0f} MB" for c, b in best.items() if b),
              flush=True)
    meta["load_after"] = round(os.getloadavg()[0], 1)
    res.setdefault("meta", {})[table] = meta
    json.dump(res, open(path, "w"), indent=1)
