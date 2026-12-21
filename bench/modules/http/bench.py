#!/usr/bin/env python3
"""Benchmarks of the http module: servers under load (wrk) and client downloads.

Two kinds of tables (RULES.md): compiled (Fledge --release, Fledge, Rust with axum and ureq, C; C# with ASP.NET Core
Kestrel (JIT and NativeAOT), Java and Kotlin with the JDK's HttpServer and Jackson, Go net/http, Zig std.http, each
with its standard HTTP client; Swift only as a client (URLSession); see bench/langs.py)
and interpreters (fledge run, fledge run --interpret, Python, Node, Bun, PHP, Ruby, Lua, LuaJIT).
Usage: bench/modules/http/bench.py [runs] [--threads N] [--loaders N] [--seconds S]
The servers get few threads (default 1) and the load comes from several wrk processes (default 4, 2 threads each),
so that the generator is not what is measured. Server CPU time per request shows the cost of each server even
where the loopback of the kernel is the limit. TLS: the same, over HTTPS, with a self-signed certificate.
Needs wrk (brew install wrk / apt install wrk), cargo, clang, openssl; the interpreters that are installed.
Prints the markdown of bench/modules/README.md, section http.
"""
import json, os, re, shutil, socket, subprocess, sys, tempfile, time, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
sys.path.insert(0, os.path.join(ROOT, "bench"))
import marks  # noqa: E402
import langs  # noqa: E402  C#, Java, Kotlin, Go, Swift, Zig: built by bench/langs.py
import native  # noqa: E402

ARGS = sys.argv[1:]
def opt(name, default):
    return type(default)(ARGS[ARGS.index(name) + 1]) if name in ARGS else default
THREADS = opt("--threads", 1)
LOADERS = opt("--loaders", 4)
SECONDS = opt("--seconds", 5)
RUNS = next((int(a) for a in ARGS if a.isdigit() and ARGS.index(a) == 0), 1)
CONNS = 64
N_DOWN, MB = 10, 64
TMP = tempfile.mkdtemp()
TOKEN = r"[A-Za-z_][A-Za-z_0-9]*|\d+|\S"
IS_MAC = sys.platform == "darwin"

def sh(c, **k):
    r = subprocess.run(c, capture_output=True, text=True, **k)
    if r.returncode:
        sys.exit(f"failed: {' '.join(c)}\n{r.stdout}{r.stderr}")
    return r.stdout

def free_port():
    s = socket.socket(); s.bind(("127.0.0.1", 0)); p = s.getsockname()[1]; s.close(); return p

def wait_port(p, proc):
    for _ in range(400):
        if proc.poll() is not None:
            return False
        try:
            socket.create_connection(("127.0.0.1", p), timeout=1).close(); return True
        except OSError:
            time.sleep(0.05)
    return False

def rss_kb(pid):
    """resident memory of the process and its children (php -S has worker processes), in KB"""
    out = subprocess.run(["ps", "-A", "-o", "pid=,ppid=,rss="], capture_output=True, text=True).stdout.split("\n")
    procs = [tuple(map(int, l.split())) for l in out if l.strip()]
    keep, total = {pid}, 0
    for _ in range(3):
        keep |= {p for p, pp, _ in procs if pp in keep}
    return sum(r for p, _, r in procs if p in keep)

def lines_tokens(path):
    t = open(path).read()
    t = re.sub(r"/\*.*?\*/", "", t, flags=re.S)
    t = re.sub(r'""".*?"""', "", t, flags=re.S)
    mark = "#" if path.endswith((".py", ".rb")) else "//"
    code = [l for l in t.splitlines() if l.strip() and not l.strip().startswith(mark) and l.strip() != "<?php"]
    text = "\n".join(code)
    return f"{len(code)} / {len(re.findall(TOKEN, text))}"  # rough tokens, as in common.py

# ---- what is measured ----
def builds():
    sh(["cargo", "build", "--release", "-q"], cwd=os.path.join(HERE, "rust"))
    rs = os.path.join(HERE, "rust", "target", "release")
    out = {}
    for mode, flags in (("fledge --release", ["--release"]), ("fledge", [])):
        for prog in ("server", "download"):
            b = os.path.join(TMP, f"{prog}{len(flags)}")
            sh([FLEDGE, "build", *flags, os.path.join(HERE, prog + ".fdg"), "-o", b])
            out[(mode, prog)] = b
    c = os.path.join(TMP, "c_server")
    sh(["clang", "-O2", "-w", "-o", c, os.path.join(HERE, "server.c"), os.path.join(ROOT, "src", "runtime.c"),
        os.path.join(ROOT, "std", "http.c"), os.path.join(ROOT, "std", "inflate.c"), "-lm", "-lpthread"] + ([] if IS_MAC else ["-ldl"]))
    out[("c", "server")] = c
    c = os.path.join(TMP, "c_download")
    sh(["clang", "-O2", "-w", "-o", c, os.path.join(HERE, "download.c"), "-lcurl"])
    out[("c", "download")] = c
    out[("rust", "server")] = os.path.join(rs, "server")
    out[("rust", "download")] = os.path.join(rs, "download")
    for lang in langs.available():
        for prog in ("server", "download"):
            src = langs.source(lang, os.path.join(HERE, prog))
            if not src:  # Swift: no HTTP server without packages
                continue
            try:
                out[(lang, prog)] = langs.build(lang, src, os.path.join(TMP, f"{prog}-{lang.replace(' ', '').replace('#', 'sharp')}"))
            except RuntimeError as e:
                print(f"{lang} {prog} not built: {str(e)[-500:]}", file=sys.stderr)
    return out

# how each runtime is held to THREADS cores: .NET and the JVM by the processor count they see (thread pool, GC,
# Kestrel's I/O threads, the carrier threads of virtual threads), Go by GOMAXPROCS (set for every server). Zig's
# std.http.Server has a thread per connection (std.Io.Threaded), like Ruby's server, so it is not limited.
LANG_ENV = {"C#": {"DOTNET_PROCESSOR_COUNT": str(THREADS)}, "C# AOT": {"DOTNET_PROCESSOR_COUNT": str(THREADS)},
            "Java": {"JAVA_TOOL_OPTIONS": f"-XX:ActiveProcessorCount={THREADS}"},
            "Kotlin": {"JAVA_TOOL_OPTIONS": f"-XX:ActiveProcessorCount={THREADS}"}}

def h(name):
    return os.path.join(HERE, name)

def servers(b):
    """column -> (command with {port}, env, binary, source), or None when it cannot run here"""
    have = shutil.which
    comp = {
        "fledge --release": ([b[("fledge --release", "server")], "{port}"], {}, b[("fledge --release", "server")], h("server.fdg")),
        "fledge": ([b[("fledge", "server")], "{port}"], {}, b[("fledge", "server")], h("server.fdg")),
        "rust": ([b[("rust", "server")], "{port}", str(THREADS)], {}, b[("rust", "server")], h("rust/src/server.rs")),
        "c": ([b[("c", "server")], "{port}"], {}, b[("c", "server")], h("server.c")),
    }
    for lang in langs.COLS:
        if (lang, "server") in b:
            x = b[(lang, "server")]
            comp[lang] = ([*x.cmd, "{port}"], LANG_ENV.get(lang, {}), x.size, langs.source(lang, h("server")))
    interp = {
        "fledge run": ([FLEDGE, "run", h("server.fdg"), "{port}"], {}, None, h("server.fdg")),
        "fledge interp": None,  # the interpreter cannot give a Fledge function to C (http.serve)
        "python": ([sys.executable, h("server.py"), "{port}"], {}, None, h("server.py")),
        "node": (["node", h("server.js"), "{port}"], {}, None, h("server.js")) if have("node") else None,
        "bun": (["bun", h("server.bun.js"), "{port}"], {}, None, h("server.bun.js")) if have("bun") else None,
        "php": (["php", h("server.php"), "{port}"], {}, None, h("server.php")) if have("php") else None,
        "ruby": (["ruby", h("server.rb"), "{port}"], {}, None, h("server.rb")) if have("ruby") else None,
        "lua": None,     # no HTTP server in Lua's standard library (luasocket is not installed)
        "luajit": None,
    }
    return comp, interp

def clients(b, url):
    have = shutil.which
    n = str(N_DOWN)
    comp = {
        "fledge --release": ([b[("fledge --release", "download")], url, n], h("download.fdg")),
        "fledge": ([b[("fledge", "download")], url, n], h("download.fdg")),
        "rust": ([b[("rust", "download")], url, n], h("rust/src/download.rs")),
        "c": ([b[("c", "download")], url, n], h("download.c")),
    }
    for lang in langs.COLS:
        if (lang, "download") in b:
            comp[lang] = ([*b[(lang, "download")].cmd, url, n], langs.source(lang, h("download")))
    interp = {
        "fledge run": ([FLEDGE, "run", h("download.fdg"), url, n], h("download.fdg")),
        "fledge interp": ([FLEDGE, "run", "--interpret", h("download.fdg"), url, n], h("download.fdg")),
        "python": ([sys.executable, h("download.py"), url, n], h("download.py")),
        "node": (["node", h("download.mjs"), url, n], h("download.mjs")) if have("node") else None,
        "bun": (["bun", h("download.mjs"), url, n], h("download.mjs")) if have("bun") else None,
        "php": (["php", "-d", "memory_limit=-1", h("download.php"), url, n], h("download.php")) if have("php") else None,
        "ruby": (["ruby", h("download.rb"), url, n], h("download.rb")) if have("ruby") else None,
        "lua": None,     # no HTTP client in Lua's standard library
        "luajit": None,
    }
    return comp, interp

def cpu_s(pid):
    """CPU time (user and system) of the process and its children, in seconds"""
    out = subprocess.run(["ps", "-A", "-o", "pid=,ppid=,time="], capture_output=True, text=True).stdout.split("\n")
    procs = []
    for l in out:
        f = l.split()
        if len(f) == 3:
            t = 0.0
            for part in f[2].replace("-", ":").split(":"):
                t = t * 60 + float(part)
            procs.append((int(f[0]), int(f[1]), t))
    keep = {pid}
    for _ in range(3):
        keep |= {p for p, pp, _ in procs if pp in keep}
    return sum(t for p, _, t in procs if p in keep)

def wrk(url, pid):
    """LOADERS wrk processes at once: requests/s summed, p50 averaged, p99 the worst; server CPU us per request"""
    c0 = cpu_s(pid)
    ps = [subprocess.Popen(["wrk", "-t", "2", "-c", str(CONNS // LOADERS), "-d", f"{SECONDS}s", "--latency", url],
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) for _ in range(LOADERS)]
    outs = [p.communicate()[0] for p in ps]
    cpu = cpu_s(pid) - c0
    def ms(out, label):
        m = re.search(label + r"\s+([\d.]+)(us|ms|s)\b", out)
        v = float(m.group(1))
        return v / 1000 if m.group(2) == "us" else v * 1000 if m.group(2) == "s" else v
    rps = sum(float(re.search(r"Requests/sec:\s+([\d.]+)", o).group(1)) for o in outs)
    for out in outs:
        bad = re.search(r"Non-2xx or 3xx responses: (\d+)", out)
        errs = re.search(r"Socket errors: connect (\d+), read (\d+), write (\d+), timeout (\d+)", out)
        if bad or (errs and int(errs.group(1)) + int(errs.group(4))):
            print(f"  warning for {url}: {(bad or errs).group(0)}", file=sys.stderr)
    return rps, sum(ms(o, "50%") for o in outs) / len(outs), max(ms(o, "99%") for o in outs), cpu * 1e6 / max(rps * SECONDS, 1)

def check(port, scheme="http"):
    import ssl
    ctx = ssl._create_unverified_context()
    hello = urllib.request.urlopen(f"{scheme}://127.0.0.1:{port}/", context=ctx).read()
    items = json.loads(urllib.request.urlopen(f"{scheme}://127.0.0.1:{port}/items?n=10", context=ctx).read())
    want = [{"id": i, "name": f"item {i}", "price": i * 1.5, "tags": ["a", "b"]} for i in range(10)]
    if hello != b"Hello, World!" or items != want:
        sys.exit(f"wrong answer on port {port}: {hello!r} {items!r}")

CERT, KEY = os.path.join(TMP, "cert.pem"), os.path.join(TMP, "key.pem")

def run_server(spec, tls=False):
    cmd, env, binary, src = spec
    native.check(cmd)
    best = None
    for _ in range(RUNS):
        p = free_port()
        args = [x.replace("{port}", str(p)) for x in cmd] + ([CERT, KEY] if tls else [])
        proc = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                env=dict(os.environ, FLEDGE_HTTP_THREADS=str(THREADS), GOMAXPROCS=str(THREADS), **env))
        scheme = "https" if tls else "http"
        try:
            if not wait_port(p, proc):
                sys.exit(f"server did not start: {cmd}")
            check(p, scheme)
            hello = wrk(f"{scheme}://127.0.0.1:{p}/", proc.pid)
            js = wrk(f"{scheme}://127.0.0.1:{p}/items?n=10", proc.pid) if not tls else None
            mem = rss_kb(proc.pid)
        finally:
            subprocess.run(["pkill", "-P", str(proc.pid)], capture_output=True)
            proc.kill(); proc.wait()
        if best is None or hello[0] > best[0][0]:
            best = (hello, js, mem)
    size = binary if isinstance(binary, int) else os.path.getsize(binary) if binary else None  # langs.build gives the size
    return {"hello": best[0], "json": best[1], "mem": best[2], "size": size,
            "src": lines_tokens(src)}

def run_client(spec):
    cmd, src = spec
    native.check(cmd)
    best = None
    for _ in range(max(RUNS, 3)):
        t = time.perf_counter()
        r = subprocess.run(["/usr/bin/time", "-l" if IS_MAC else "-v", *cmd], capture_output=True, text=True)
        dt = time.perf_counter() - t
        if r.returncode or not r.stdout.split() or r.stdout.split()[-1] != str(N_DOWN * (MB << 20)):
            sys.exit(f"download failed: {cmd}: {r.stdout[-200:]} {r.stderr[-400:]}")
        m = re.search(r"(\d+)\s+maximum resident set size", r.stderr) or re.search(r"Maximum resident set size \(kbytes\): (\d+)", r.stderr)
        kb = int(m.group(1)) // (1024 if IS_MAC else 1)
        if best is None or dt < best[0]:
            best = (dt, kb)
    return {"mbs": N_DOWN * MB / best[0], "mem": best[1] / 1024, "src": lines_tokens(src) if src else ""}

# ---- tables ----
def table(chart, cols, rows, higher=False):
    out = [chart, ""]
    if higher:
        out.append("<!-- higher is better -->")
    out.append("| | " + " | ".join(cols) + " |")
    out.append("|---|" + "---:|" * len(cols))
    for label, cells in rows:
        out.append("| " + label + " | " + " | ".join(marks.mark_row(cells, higher)) + " |")
    return "\n".join(out) + "\n"

def cell(r, f):
    return "n/a" if r is None else f(r)

def main():
    load = os.getloadavg()[0]
    print(f"load average {load:.1f}", file=sys.stderr)
    b = builds()
    ossl = "/opt/homebrew/opt/openssl@3/bin/openssl" if os.path.exists("/opt/homebrew/opt/openssl@3/bin/openssl") else "openssl"
    sh([ossl, "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-keyout", KEY, "-out", CERT,
        "-days", "2", "-subj", "/CN=localhost"])
    comp_s, interp_s = servers(b)
    res, tls = {}, {}
    for name, spec in {**comp_s, **interp_s}.items():
        res[name] = run_server(spec) if spec else None
        # TLS: the Fledge engine (Fledge and C); axum would need rustls, the interpreters their own TLS setup
        tls[name] = run_server(spec, tls=True) if spec and name in ("fledge --release", "fledge", "c", "fledge run") else None
        if spec:
            print(f"  {name}: hello {res[name]['hello'][0]:.0f}/s, json {res[name]['json'][0]:.0f}/s"
                  + (f", tls {tls[name]['hello'][0]:.0f}/s" if tls[name] else ""), file=sys.stderr)
    node = subprocess.Popen(["node", h("server.js"), str(p := free_port())], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        wait_port(p, node)
        comp_c, interp_c = clients(b, f"http://127.0.0.1:{p}/big")
        down = {}
        for name, spec in {**comp_c, **interp_c}.items():
            down[name] = run_client(spec) if spec else None
            if spec:
                print(f"  {name}: {down[name]['mbs']:.0f} MB/s", file=sys.stderr)
    finally:
        node.kill(); node.wait()

    date = time.strftime("%Y-%m-%d")
    cap = f"Apple M3 Ultra, {date}, load {load:.0f}"
    o = []
    o.append(f"Apple M3 Ultra, macOS 15.6, {date}, load about {load:.0f} (other agents). Servers: {THREADS} thread(s) where "
             f"they have threads; load from {LOADERS} wrk processes at once, 2 threads each, {CONNS} connections in all, "
             f"{SECONDS} s per run, best of {RUNS}. Downloads: {N_DOWN} x {MB} MB from a local Node server, best of {max(RUNS, 3)}.\n")
    for kind, cols in (("compiled", list(comp_s)), ("interpreters", list(interp_s))):
        o.append(f"### Server, {kind}: requests per second\n")
        o.append(table(f'<!-- chart: http-{kind}-rps unit="/s" higher title="http server ({kind}): requests per second" caption="{cap}" -->', cols, [
            ("hello", [cell(res[c], lambda r: f"{r['hello'][0]:,.0f}") for c in cols]),
            ("JSON, 10 items", [cell(res[c], lambda r: f"{r['json'][0]:,.0f}") for c in cols]),
            ("hello, TLS", [cell(tls[c], lambda r: f"{r['hello'][0]:,.0f}") for c in cols]),
        ], higher=True))
        o.append(f"### Server, {kind}: CPU time of the server per request, us\n")
        o.append(table(f'<!-- chart: http-{kind}-cpu unit=" us" title="http server ({kind}): CPU per request" caption="{cap}" -->', cols, [
            ("hello", [cell(res[c], lambda r: f"{r['hello'][3]:.1f}") for c in cols]),
            ("JSON, 10 items", [cell(res[c], lambda r: f"{r['json'][3]:.1f}") for c in cols]),
            ("hello, TLS", [cell(tls[c], lambda r: f"{r['hello'][3]:.1f}") for c in cols]),
        ]))
        o.append(f"### Server, {kind}: latency under load, ms\n")
        o.append(table(f'<!-- chart: http-{kind}-latency unit=" ms" title="http server ({kind}): latency" caption="{cap}" -->', cols, [
            ("hello p50", [cell(res[c], lambda r: f"{r['hello'][1]:.2f}") for c in cols]),
            ("hello p99", [cell(res[c], lambda r: f"{r['hello'][2]:.2f}") for c in cols]),
            ("JSON p50", [cell(res[c], lambda r: f"{r['json'][1]:.2f}") for c in cols]),
            ("JSON p99", [cell(res[c], lambda r: f"{r['json'][2]:.2f}") for c in cols]),
            ("TLS p50", [cell(tls[c], lambda r: f"{r['hello'][1]:.2f}") for c in cols]),
            ("TLS p99", [cell(tls[c], lambda r: f"{r['hello'][2]:.2f}") for c in cols]),
        ]))
        o.append(f"### Server, {kind}: memory after the load, MB\n")
        o.append(table(f'<!-- chart: http-{kind}-memory unit=" MB" title="http server ({kind}): memory" caption="{cap}" -->', cols,
                       [("memory, MB", [cell(res[c], lambda r: f"{r['mem'] / 1024:.1f}") for c in cols]),
                        ("memory with TLS, MB", [cell(tls[c], lambda r: f"{r['mem'] / 1024:.1f}") for c in cols])]))
        rows = [("source: lines / tokens", [cell(res[c], lambda r: r["src"]) for c in cols])]
        if kind == "compiled":
            rows.insert(0, ("binary, KB", [cell(res[c], lambda r: f"{r['size'] // 1024}") for c in cols]))
        o.append(f"### Server, {kind}: size\n")
        o.append(table(f'<!-- chart: http-{kind}-size unit="" title="http server ({kind}): size" caption="{cap}" -->', cols, rows))
    for kind, cols in (("compiled", list(comp_c)), ("interpreters", list(interp_c))):
        o.append(f"### Client, {kind}: download throughput, MB/s\n")
        o.append(table(f'<!-- chart: http-{kind}-download unit=" MB/s" higher title="http client ({kind}): download" caption="{cap}" -->', cols, [
            (f"{N_DOWN} x {MB} MB", [cell(down[c], lambda r: f"{r['mbs']:,.0f}") for c in cols]),
        ], higher=True))
        o.append(table(f'<!-- chart: http-{kind}-download-memory unit=" MB" title="http client ({kind}): peak memory" caption="{cap}" -->', cols, [
            ("peak memory, MB", [cell(down[c], lambda r: f"{r['mem']:.0f}") for c in cols]),
        ]))
    print("\n".join(o))

try:
    main()
finally:
    shutil.rmtree(TMP, ignore_errors=True)  # the C# and JVM builds are some MB each
