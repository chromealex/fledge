#!/usr/bin/env python3
"""Benchmarks of the http module: servers under load (wrk) and client downloads.

Two kinds of tables (RULES.md): compiled (Fledge --release, Fledge, Rust with axum and ureq, C; Go when it is
installed) and interpreters (fledge run, fledge run --interpret, Python, Node, Bun, PHP, Ruby, Lua, LuaJIT).
Usage: bench/modules/http/bench.py [runs] [--threads N] [--seconds S]
Needs wrk (brew install wrk / apt install wrk), cargo, clang; the interpreters that are installed.
Prints the markdown of bench/modules/README.md, section http.
"""
import json, os, re, shutil, socket, subprocess, sys, tempfile, time, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
sys.path.insert(0, os.path.join(ROOT, "bench"))
import marks  # noqa: E402

ARGS = sys.argv[1:]
def opt(name, default):
    return type(default)(ARGS[ARGS.index(name) + 1]) if name in ARGS else default
THREADS = opt("--threads", 4)
SECONDS = opt("--seconds", 5)
RUNS = next((int(a) for a in ARGS if a.isdigit() and ARGS.index(a) == 0), 1)
CONNS = 64
N_DOWN, MB = 10, 64
TMP = tempfile.mkdtemp()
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
    tok = None
    r = subprocess.run(["node", "-e", "const {encode}=require('gpt-tokenizer/encoding/o200k_base');"
                        "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(encode(s).length))"],
                       input=text, capture_output=True, text=True, cwd=os.path.join(ROOT, "bench"))
    if r.returncode == 0 and r.stdout.strip().isdigit():
        tok = int(r.stdout)
    return f"{len(code)} / {tok}" if tok else str(len(code))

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
        os.path.join(ROOT, "std", "http.c"), "-lm", "-lpthread"] + ([] if IS_MAC else ["-ldl"]))
    out[("c", "server")] = c
    out[("rust", "server")] = os.path.join(rs, "server")
    out[("rust", "download")] = os.path.join(rs, "download")
    if shutil.which("go"):
        g = os.path.join(TMP, "go_server")
        sh(["go", "build", "-o", g, os.path.join(HERE, "server.go")])
        out[("go", "server")] = g
    return out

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
    if ("go", "server") in b:
        comp["go"] = ([b[("go", "server")], "{port}"], {}, b[("go", "server")], h("server.go"))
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
        "c": (["sh", "-c", f"for i in $(seq {n}); do curl -s -o /dev/null {url}; done; echo {N_DOWN * (MB << 20)}"], None),
    }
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

def wrk(url):
    out = sh(["wrk", "-t", str(min(THREADS, 4)), "-c", str(CONNS), "-d", f"{SECONDS}s", "--latency", url])
    rps = float(re.search(r"Requests/sec:\s+([\d.]+)", out).group(1))
    def ms(label):
        m = re.search(label + r"\s+([\d.]+)(us|ms|s)\b", out)
        v = float(m.group(1))
        return v / 1000 if m.group(2) == "us" else v * 1000 if m.group(2) == "s" else v
    bad = re.search(r"Non-2xx or 3xx responses: (\d+)", out)
    errs = re.search(r"Socket errors: connect (\d+), read (\d+), write (\d+), timeout (\d+)", out)
    if bad or (errs and int(errs.group(1)) + int(errs.group(4))):
        print(f"  warning for {url}: {(bad or errs).group(0)}", file=sys.stderr)
    return rps, ms("50%"), ms("99%")

def check(port):
    hello = urllib.request.urlopen(f"http://127.0.0.1:{port}/").read()
    items = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/items?n=10").read())
    want = [{"id": i, "name": f"item {i}", "price": i * 1.5, "tags": ["a", "b"]} for i in range(10)]
    if hello != b"Hello, World!" or items != want:
        sys.exit(f"wrong answer on port {port}: {hello!r} {items!r}")

def run_server(spec):
    cmd, env, binary, src = spec
    best = None
    for _ in range(RUNS):
        p = free_port()
        proc = subprocess.Popen([x.replace("{port}", str(p)) for x in cmd], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                env=dict(os.environ, FLEDGE_HTTP_THREADS=str(THREADS), GOMAXPROCS=str(THREADS), **env))
        try:
            if not wait_port(p, proc):
                sys.exit(f"server did not start: {cmd}")
            check(p)
            hello = wrk(f"http://127.0.0.1:{p}/")
            js = wrk(f"http://127.0.0.1:{p}/items?n=10")
            mem = rss_kb(proc.pid)
        finally:
            subprocess.run(["pkill", "-P", str(proc.pid)], capture_output=True)
            proc.kill(); proc.wait()
        if best is None or hello[0] > best[0][0]:
            best = (hello, js, mem)
    return {"hello": best[0], "json": best[1], "mem": best[2], "size": os.path.getsize(binary) if binary else None,
            "src": lines_tokens(src)}

def run_client(spec):
    cmd, src = spec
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
    comp_s, interp_s = servers(b)
    res = {}
    for name, spec in {**comp_s, **interp_s}.items():
        res[name] = run_server(spec) if spec else None
        if spec:
            print(f"  {name}: hello {res[name]['hello'][0]:.0f}/s, json {res[name]['json'][0]:.0f}/s", file=sys.stderr)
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
    o.append(f"Apple M3 Ultra, macOS 15.6, {date}, load about {load:.0f} (other agents). Servers: {THREADS} threads where "
             f"they have threads; load from wrk, {min(THREADS, 4)} threads, {CONNS} connections, {SECONDS} s per run, "
             f"best of {RUNS}. Downloads: {N_DOWN} x {MB} MB from a local Node server, best of {max(RUNS, 3)}.\n")
    for kind, cols in (("compiled", list(comp_s)), ("interpreters", list(interp_s))):
        o.append(f"### Server, {kind}: requests per second\n")
        o.append(table(f'<!-- chart: http-{kind}-rps unit="/s" higher title="http server ({kind}): requests per second" caption="{cap}" -->', cols, [
            ("hello", [cell(res[c], lambda r: f"{r['hello'][0]:,.0f}") for c in cols]),
            ("JSON, 10 items", [cell(res[c], lambda r: f"{r['json'][0]:,.0f}") for c in cols]),
        ], higher=True))
        o.append(f"### Server, {kind}: latency under load, ms\n")
        o.append(table(f'<!-- chart: http-{kind}-latency unit=" ms" title="http server ({kind}): latency" caption="{cap}" -->', cols, [
            ("hello p50", [cell(res[c], lambda r: f"{r['hello'][1]:.2f}") for c in cols]),
            ("hello p99", [cell(res[c], lambda r: f"{r['hello'][2]:.2f}") for c in cols]),
            ("JSON p50", [cell(res[c], lambda r: f"{r['json'][1]:.2f}") for c in cols]),
            ("JSON p99", [cell(res[c], lambda r: f"{r['json'][2]:.2f}") for c in cols]),
        ]))
        o.append(f"### Server, {kind}: memory after the load, binary, source\n")
        rows = [("memory, MB", [cell(res[c], lambda r: f"{r['mem'] / 1024:.1f}") for c in cols])]
        if kind == "compiled":
            rows.append(("binary, KB", [cell(res[c], lambda r: f"{r['size'] // 1024}") for c in cols]))
        o.append(table(f'<!-- chart: http-{kind}-memory unit=" MB" title="http server ({kind}): memory" caption="{cap}" -->', cols, rows))
        o.append("| source: lines / tokens | " + " | ".join(cell(res[c], lambda r: r["src"]) for c in cols) + " |\n")
    for kind, cols in (("compiled", list(comp_c)), ("interpreters", list(interp_c))):
        o.append(f"### Client, {kind}: download throughput, MB/s\n")
        o.append(table(f'<!-- chart: http-{kind}-download unit=" MB/s" higher title="http client ({kind}): download" caption="{cap}" -->', cols, [
            (f"{N_DOWN} x {MB} MB", [cell(down[c], lambda r: f"{r['mbs']:,.0f}") for c in cols]),
        ], higher=True))
        o.append(table(f'<!-- chart: http-{kind}-download-memory unit=" MB" title="http client ({kind}): peak memory" caption="{cap}" -->', cols, [
            ("peak memory, MB", [cell(down[c], lambda r: f"{r['mem']:.0f}") for c in cols]),
        ]))
    print("\n".join(o))

main()
