#!/usr/bin/env python3
"""Benchmarks of the http module: servers under load (wrk) and client downloads, against Rust (axum, ureq), C (the
same server engine with C handlers), Node and Python; Go when it is installed (none here yet).

Usage: bench/modules/http/run.py [--threads N] [--seconds S] [--markdown]
Needs wrk (brew install wrk / apt install wrk), cargo, clang, node, python3. Prints the tables of
bench/modules/README.md; with --markdown only the tables.
"""
import json, os, re, shutil, socket, subprocess, sys, tempfile, time, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
ARGS = sys.argv[1:]
def opt(name, default):
    return type(default)(ARGS[ARGS.index(name) + 1]) if name in ARGS else default
THREADS = opt("--threads", 4)
SECONDS = opt("--seconds", 5)
CONNS = 64
TMP = tempfile.mkdtemp()
sys.path.insert(0, os.path.join(ROOT, "bench"))
try:
    import marks, charts  # noqa: F401  (bench/marks.py, bench/charts.py)
except ImportError:
    marks = charts = None

def sh(c, **k):
    r = subprocess.run(c, capture_output=True, text=True, **k)
    if r.returncode:
        sys.exit(f"failed: {' '.join(c)}\n{r.stdout}{r.stderr}")
    return r.stdout

def free_port():
    s = socket.socket(); s.bind(("127.0.0.1", 0)); p = s.getsockname()[1]; s.close(); return p

def wait_port(p):
    for _ in range(200):
        try:
            socket.create_connection(("127.0.0.1", p), timeout=1).close(); return
        except OSError:
            time.sleep(0.05)
    sys.exit(f"server on {p} did not start")

def rss_kb(pid):
    """resident memory of the process and its children, in KB"""
    out = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True).stdout.split()
    return int(out[0]) if out else 0

def lines_tokens(path):
    t = open(path).read()
    t = re.sub(r"/\*.*?\*/", "", t, flags=re.S)
    mark = "#" if path.endswith(".py") else "//"
    code = [l for l in t.splitlines() if l.strip() and not l.strip().startswith(mark) and not l.strip().startswith('"""')]
    text = "\n".join(code)
    try:
        r = subprocess.run(["node", "-e", "const {encode}=require('gpt-tokenizer/encoding/o200k_base');"
                            "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(encode(s).length))"],
                           input=text, capture_output=True, text=True, cwd=os.path.join(ROOT, "bench"))
        tok = int(r.stdout) if r.returncode == 0 else None
    except (OSError, ValueError):
        tok = None
    return len(code), tok

def build():
    """name -> (command to start with PORT, binary or None, source)"""
    sh(["cargo", "build", "--release", "-q"], cwd=os.path.join(HERE, "rust"))
    rs = os.path.join(HERE, "rust", "target", "release")
    fd = os.path.join(TMP, "fledge_server")
    sh([FLEDGE, "build", "--release", os.path.join(HERE, "server.fdg"), "-o", fd])
    c = os.path.join(TMP, "c_server")
    sh(["clang", "-O2", "-w", "-o", c, os.path.join(HERE, "server.c"), os.path.join(ROOT, "src", "runtime.c"),
        os.path.join(ROOT, "std", "http.c"), "-lm", "-lpthread"] + (["-ldl"] if sys.platform.startswith("linux") else []))
    servers = {
        "Fledge": ([fd], fd, os.path.join(HERE, "server.fdg")),
        "Rust (axum)": ([os.path.join(rs, "server"), "{port}", str(THREADS)], os.path.join(rs, "server"), os.path.join(HERE, "rust", "src", "server.rs")),
        "C (same server, C handlers)": ([c], c, os.path.join(HERE, "server.c")),
        "Node": (["node", os.path.join(HERE, "server.js")], None, os.path.join(HERE, "server.js")),
        "Python (asyncio)": ([sys.executable, os.path.join(HERE, "server.py")], None, os.path.join(HERE, "server.py")),
    }
    if shutil.which("go"):
        g = os.path.join(TMP, "go_server")
        sh(["go", "build", "-o", g, os.path.join(HERE, "server.go")])
        servers["Go (net/http)"] = ([g], g, os.path.join(HERE, "server.go"))
    return servers

def start(cmd):
    p = free_port()
    c = [x.replace("{port}", str(p)) for x in cmd]
    if "{port}" not in " ".join(cmd):
        c.append(str(p))
    env = dict(os.environ, FLEDGE_HTTP_THREADS=str(THREADS), GOMAXPROCS=str(THREADS))
    proc = subprocess.Popen(c, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env)
    wait_port(p)
    return proc, p

def wrk(url):
    out = sh(["wrk", "-t", str(min(THREADS, 4)), "-c", str(CONNS), "-d", f"{SECONDS}s", "--latency", url])
    rps = float(re.search(r"Requests/sec:\s+([\d.]+)", out).group(1))
    def ms(label):
        m = re.search(label + r"\s+([\d.]+)(us|ms|s)\b", out)
        v = float(m.group(1))
        return v / 1000 if m.group(2) == "us" else v * 1000 if m.group(2) == "s" else v
    errs = re.search(r"Non-2xx or 3xx responses: (\d+)|Socket errors: (.*)", out)
    if errs:
        print(f"  warning: {errs.group(0)} for {url}", file=sys.stderr)
    return rps, ms("50%"), ms("99%")

def check(port):
    """the answers of a server, compared as JSON"""
    h = urllib.request.urlopen(f"http://127.0.0.1:{port}/").read()
    j = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/items?n=10").read())
    want = [{"id": i, "name": f"item {i}", "price": i * 1.5, "tags": ["a", "b"]} for i in range(10)]
    if h != b"Hello, World!" or j != want:
        sys.exit(f"wrong answer on port {port}: {h!r} {j!r}")

def servers_bench(servers):
    rows = {}
    for name, (cmd, binary, src) in servers.items():
        proc, port = start(cmd)
        try:
            check(port)
            hello = wrk(f"http://127.0.0.1:{port}/")
            js = wrk(f"http://127.0.0.1:{port}/items?n=10")
            mem = rss_kb(proc.pid)
        finally:
            proc.kill(); proc.wait()
        size = os.path.getsize(binary) if binary else None
        rows[name] = (hello, js, mem, size, lines_tokens(src))
        print(f"  {name}: hello {hello[0]:.0f}/s, json {js[0]:.0f}/s, {mem} KB", file=sys.stderr)
    return rows

def downloads():
    """client throughput: 10 downloads of 64 MB from the Node server"""
    proc, port = start(["node", os.path.join(HERE, "server.js")])
    url = f"http://127.0.0.1:{port}/big"
    n = 10
    rs = os.path.join(HERE, "rust", "target", "release", "download")
    fd = os.path.join(TMP, "fledge_download")
    sh([FLEDGE, "build", "--release", os.path.join(HERE, "download.fdg"), "-o", fd])
    clients = {
        "Fledge (http.get)": ([fd, url, str(n)], os.path.join(HERE, "download.fdg")),
        "Rust (ureq)": ([rs, url, str(n)], os.path.join(HERE, "rust", "src", "download.rs")),
        "curl (C, libcurl)": (["sh", "-c", f"for i in $(seq {n}); do curl -s -o /dev/null {url}; done; echo {n * (64 << 20)}"], None),
        "Node (fetch)": (["node", os.path.join(HERE, "download.mjs"), url, str(n)], os.path.join(HERE, "download.mjs")),
        "Python (urllib)": ([sys.executable, os.path.join(HERE, "download.py"), url, str(n)], os.path.join(HERE, "download.py")),
    }
    timer = "/usr/bin/time"
    flag = "-l" if sys.platform == "darwin" else "-v"
    rows = {}
    try:
        for name, (cmd, src) in clients.items():
            best = None
            for _ in range(3):
                t = time.perf_counter()
                r = subprocess.run([timer, flag] + cmd, capture_output=True, text=True)
                dt = time.perf_counter() - t
                if r.returncode or r.stdout.split()[-1] != str(n * (64 << 20)):
                    sys.exit(f"{name} failed: {r.stdout[-200:]} {r.stderr[-400:]}")
                m = re.search(r"(\d+)\s+maximum resident set size", r.stderr) or re.search(r"Maximum resident set size \(kbytes\): (\d+)", r.stderr)
                kb = int(m.group(1)) // (1024 if sys.platform == "darwin" else 1)
                if best is None or dt < best[0]:
                    best = (dt, kb)
            rows[name] = (n * 64 / best[0], best[1], lines_tokens(src) if src else None)
            print(f"  {name}: {rows[name][0]:.0f} MB/s", file=sys.stderr)
    finally:
        proc.kill(); proc.wait()
    return rows

def fmt_table(head, rows, chart=None):
    out = []
    if chart:
        out.append(chart)
    out.append("| " + " | ".join(head) + " |")
    out.append("|" + "---|" * len(head))
    for r in rows:
        out.append("| " + " | ".join(r) + " |")
    return "\n".join(out)

def main():
    load = os.getloadavg()[0]
    print(f"load average {load:.1f}", file=sys.stderr)
    servers = build()
    s = servers_bench(servers)
    d = downloads()
    names = list(s)
    date = time.strftime("%Y-%m-%d")
    cap = f"Apple M3 Ultra, {THREADS} server threads, wrk {min(THREADS, 4)} threads {CONNS} connections {SECONDS} s, load {load:.0f}, {date}"
    tok = lambda lt: f"{lt[0]} / {lt[1]}" if lt and lt[1] else (str(lt[0]) if lt else "")
    print(fmt_table(["Server", *names], [
        ["hello: requests/s", *[f"{s[n][0][0]:,.0f}" for n in names]],
        ["JSON, 10 items: requests/s", *[f"{s[n][1][0]:,.0f}" for n in names]],
    ], f'<!-- chart: http_rps unit="/s" higher title="http server: requests per second" caption="{cap}" -->'))
    print()
    print(fmt_table(["Latency", *names], [
        ["hello p50 ms", *[f"{s[n][0][1]:.2f}" for n in names]],
        ["hello p99 ms", *[f"{s[n][0][2]:.2f}" for n in names]],
        ["JSON p50 ms", *[f"{s[n][1][1]:.2f}" for n in names]],
        ["JSON p99 ms", *[f"{s[n][1][2]:.2f}" for n in names]],
    ], f'<!-- chart: http_latency unit=" ms" title="http server: latency under load" caption="{cap}" -->'))
    print()
    print(fmt_table(["Size", *names], [
        ["server memory after the runs, MB", *[f"{s[n][2] / 1024:.1f}" for n in names]],
        ["binary, KB", *[f"{s[n][3] // 1024}" if s[n][3] else "runtime" for n in names]],
        ["program lines / tokens", *[tok(s[n][4]) for n in names]],
    ], f'<!-- chart: http_size unit="" title="http server: memory, size, program" caption="{cap}" -->'))
    print()
    dn = list(d)
    print(fmt_table(["Client", *dn], [
        ["download 10 x 64 MB, MB/s", *[f"{d[n][0]:,.0f}" for n in dn]],
        ["peak memory, MB", *[f"{d[n][1] / 1024:.0f}" for n in dn]],
        ["program lines / tokens", *[tok(d[n][2]) for n in dn]],
    ], f'<!-- chart: http_download unit=" MB/s" higher title="http client: download from a local server" caption="Apple M3 Ultra, best of 3, load {load:.0f}, {date}" -->'))

main()
