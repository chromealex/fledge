#!/usr/bin/env python3
"""Handlers that wait: waits.py SERVER [CERT KEY], the built waits.fdg. A request that waits holds no thread, so
one thread serves hundreds of them at once, also when they ask the server itself. FLEDGE_TEST_SANITIZED=1: for a build with a sanitizer."""
import atexit, os, re, socket, ssl, subprocess, sys, tempfile, time

tls = len(sys.argv) > 2
# built with a sanitizer: no full stack (ThreadSanitizer hangs there) and no look at the memory
san = "FLEDGE_TEST_SANITIZED" in os.environ
win = sys.platform in ("win32", "cygwin", "msys")
context = ssl.create_default_context(cafile=sys.argv[2]) if tls else None
bad = []
try:
    import resource
    hard = resource.getrlimit(resource.RLIMIT_NOFILE)[1]
    resource.setrlimit(resource.RLIMIT_NOFILE, (4096 if hard == resource.RLIM_INFINITY else min(4096, hard), hard))
except ImportError:
    pass  # Windows has no such limit


def check(ok, what):
    if not ok:
        bad.append(what)
        print("FAIL waits:", what)


class Server:
    def __init__(self, threads):
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            self.port = s.getsockname()[1]
        self.err = tempfile.TemporaryFile()
        self.p = subprocess.Popen([sys.argv[1], str(self.port), str(threads)] + sys.argv[2:],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.err)
        atexit.register(self.p.kill)
        end = time.time() + 120
        while True:
            try:
                socket.create_connection(("127.0.0.1", self.port), timeout=1).close()
                return
            except OSError:
                if self.p.poll() is not None or time.time() > end:
                    sys.exit("FAIL waits: the server did not start: " + self.errors())
                time.sleep(0.05)

    def errors(self):
        self.err.seek(0)
        return self.err.read().decode("utf-8", "replace")

    def connect(self):
        s = socket.create_connection(("127.0.0.1", self.port), timeout=60)
        return context.wrap_socket(s, server_hostname="localhost") if tls else s

    def ask(self, *paths):
        s = self.connect()
        s.sendall(b"".join(f"GET {p} HTTP/1.1\r\nHost: x\r\n\r\n".encode() for p in paths))
        return s

    def many(self, paths):
        """All of them at once, each on its own connection; the answers and the seconds from the first to the last."""
        start = time.time()
        all = [self.ask(p) for p in paths]
        got = [answer(s) for s in all]
        for s in all:
            s.close()
        return got, time.time() - start

    def rss(self):
        if win:
            return 0
        return int(subprocess.run(["ps", "-o", "rss=", "-p", str(self.p.pid)], capture_output=True, text=True).stdout)


def answer(s, rest=None):
    """The next answer on s: (status, body). rest keeps what came after it."""
    got = rest.pop() if rest else b""
    try:
        while b"\r\n\r\n" not in got:
            part = s.recv(65536)
            if not part:
                return 0, "closed"
            got += part
        head, got = got.split(b"\r\n\r\n", 1)
        n = int(re.search(rb"(?i)content-length: *(\d+)", head)[1])
        while len(got) < n:
            part = s.recv(65536)
            if not part:
                return 0, "closed"
            got += part
    except OSError as e:
        return 0, str(e)
    if rest is not None:
        rest.append(got[n:])
    return int(head.split()[1]), got[:n].decode()


for threads in (1, 4):
    srv = Server(threads)
    # a handler that waits takes a page of stack, one of its arena and the buffers of its connection
    srv.many(["/nap?n=1"] * 20)
    size = srv.rss()
    all = [srv.ask("/nap?n=2000") for _ in range(200)]
    time.sleep(1)
    each = (srv.rss() - size) / 200
    check(san or tls or each < 56,  # 45 to 49 on macOS, where a page has 16 KB
          f"{threads}: {each:.0f} KB for each handler that waits")
    check([answer(s) for s in all] == [(200, "/nap")] * 200, f"{threads}: naps")
    for s in all:
        s.close()
    # connections that wait for their next request have no buffers
    size = srv.rss()
    all = [srv.ask("/a") for _ in range(400)]
    check([answer(s) for s in all] == [(200, "/a")] * 400, f"{threads}: connections that stay open")
    each = (srv.rss() - size) / 400
    check(san or tls or each < 6, f"{threads}: {each:.0f} KB for each open connection")  # 16 with a buffer of its own
    for s in all:
        s.sendall(b"GET /b HTTP/1.1\r\nHost: x\r\n\r\n")
    check([answer(s) for s in all] == [(200, "/b")] * 400, f"{threads}: the second request of open connections")
    for s in all:
        s.close()
    # 300 waits of 300 to 599 ms one after the other are over two minutes
    ms = [300 + i for i in range(300)]
    got, took = srv.many([f"/sleep?n={n}" for n in ms])
    check(got == [(200, f"/sleep{n}-199") for n in ms], f"{threads}: answers after a sleep: {[g for g in got if g[0] != 200][:3]}")
    check(took < 30, f"{threads}: 300 requests that sleep took {took:.1f} s")
    # the server asks itself: with one thread that ends only when the first request leaves the thread
    if not tls:
        got, took = srv.many([f"/get?port={srv.port}&n={n}" for n in range(1, 101)])
        check(got == [(200, f"got /sleep{n}-199") for n in range(1, 101)], f"{threads}: http.get in a handler: {[g for g in got if g[0] != 200][:3]}")
        # more streams than there are places for (255), each left open by its handler
        for _ in range(6):
            got, _ = srv.many([f"/open?port={srv.port}&n={n}" for n in range(60)])
            check(got == [(200, "/sleep1-199")] * 60, f"{threads}: http.open in a handler: {[g for g in got if g[0] != 200][:3]}")
    # an error after a wait ends that request only, also when the stack is full
    before = srv.rss()
    s = srv.ask("/sleep?n=700")
    got, _ = srv.many(["/crash?n=5", "/crash?n=6" if san else "/deep?n=5"] * 10 + ["/x"])
    check([g[0] for g in got] == [500] * 20 + [200], f"{threads}: errors after a wait: {got}")
    check(answer(s) == (200, "/sleep700-199"), f"{threads}: a request that slept while others failed")
    s.close()
    e = srv.errors()
    check((e.count('"code":"FDG1001"'), e.count('"code":"FDG1009"')) == ((20, 0) if san else (10, 10)), f"{threads}: the error lines: {e[:300]}")
    # the stacks that recursion filled, ten of 8 MB, are given back about a second later
    for _ in range(100):
        full = srv.rss()
        if full < before + 20000:
            break
        time.sleep(0.1)
    check(san or full < before + 20000, f"{threads}: {full} KB after recursion, {before} before")
    # a mutex: its holder does not leave the thread, and an error gives the mutex free
    got, _ = srv.many(["/lock?n=0", "/lock?n=1"] * 20)
    check(sorted(int(b) for c, b in got if c == 200) == list(range(20)) and sum(c == 500 for c, _ in got) == 20, f"{threads}: lock: {got}")
    # requests sent together on one connection are answered in their order
    s = srv.ask("/sleep?n=200", "/a", "/sleep?n=1", "/b")
    rest = [b""]
    got = [answer(s, rest)[1] for _ in range(4)]
    check(got == ["/sleep200-199", "/a", "/sleep1-199", "/b"], f"{threads}: pipelined: {got}")
    s.close()
    # clients that leave while their request sleeps; the memory of the server stays the same. After the first six
    # rounds the allocator still takes a few MB now and then (9 MB in six rounds, seen once; over 1000 rounds it
    # levels off), so only growth in each of three stretches of six rounds is a leak.
    # On Windows rss() is always 0: one stretch, which grows by 0.
    size, grew = None, []
    for i in range(24):
        gone = [srv.ask("/sleep?n=50") for _ in range(100)]
        for s in gone:
            s.close()
        got, _ = srv.many(["/sleep?n=60"] * 20)
        check(got == [(200, "/sleep60-199")] * 20, f"{threads}: after clients left: {got[:3]}")
        if i % 6 == 5:
            now = srv.rss()
            if size is not None:
                grew.append(now - size)
                if san or grew[-1] < 5000:
                    break
            size = now
    check(san or grew[-1] < 5000, f"{threads}: memory grew by {grew} KB in stretches of six rounds, to {size} KB")
    # http.stop lets the requests that run end
    all = [srv.ask("/sleep?n=800") for _ in range(50)]
    time.sleep(0.3)
    start = time.time()
    srv.p.stdin.close()
    got = [answer(s) for s in all]
    check(got == [(200, "/sleep800-199")] * 50, f"{threads}: requests during http.stop: {got[:3]}")
    try:
        out = srv.p.stdout.read()
        code = srv.p.wait(30)
    except subprocess.TimeoutExpired:
        out, code = b"", "no end"
    check((out.strip(), code) == (b"stopped", 0), f"{threads}: the end: {out} {code} {srv.errors()[-300:]}")
    check(time.time() - start < 10, f"{threads}: http.stop took {time.time() - start:.1f} s")
sys.exit(1 if bad else 0)
