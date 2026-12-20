#!/usr/bin/env python3
"""Clients that go on sending after the server's last answer: late.py SERVER [CERT KEY], the built late.fdg.
Its one thread keeps the newest 256 of them, answers others meanwhile, and http.stop does not wait for them."""
import atexit, socket, ssl, subprocess, sys, tempfile, threading, time
from pathlib import Path

KEEP = 256  # H_LATE_MAX in std/http.c
tls = len(sys.argv) > 2
N = 300 if tls else 1000
try:
    import resource
    hard = resource.getrlimit(resource.RLIMIT_NOFILE)[1]
    resource.setrlimit(resource.RLIMIT_NOFILE, (4096 if hard == resource.RLIM_INFINITY else min(4096, hard), hard))
except ImportError:
    pass  # Windows has no such limit
context = ssl.create_default_context(cafile=sys.argv[2]) if tls else None
bad = []
with tempfile.TemporaryDirectory() as tmp:
    # Let the server bind a free port. A client can take a port between a probe and a bind.
    ready = Path(tmp) / "port"
    server = subprocess.Popen([sys.argv[1], str(ready)] + sys.argv[2:], stdout=subprocess.PIPE, text=True)
    atexit.register(server.kill)
    for i in range(600):
        if server.poll() is not None:
            sys.exit("FAIL late clients: server exited before listening")
        if ready.exists() and (line := ready.read_text()).endswith("\n"):
            port = int(line)
            break
        time.sleep(0.1)
    else:
        sys.exit("FAIL late clients: server did not start")


def connect():
    s = socket.create_connection(("127.0.0.1", port), timeout=10)
    return context.wrap_socket(s, server_hostname="localhost") if tls else s


def get(path):
    with connect() as s:
        s.sendall(f"GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n".encode())
        got = b""
        while b"\r\n\r\nok" not in got:
            part = s.recv(4096)
            if not part:
                break
            got += part
    return got


clients = []
for i in range(N):
    s = connect()
    s.sendall(b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 100000\r\n\r\n")
    clients.append(s)
lost, over = set(), threading.Event()


def drip():
    while not over.is_set():
        for i, s in enumerate(clients):
            if i not in lost:
                try:
                    s.sendall(b"a")
                except OSError:
                    lost.add(i)
        over.wait(0.5)


sender = threading.Thread(target=drip, daemon=True)
sender.start()
slowest = 0
until = time.time() + 5  # more than the 2 s of silence
while time.time() < until:
    t = time.time()
    if not get("/").startswith(b"HTTP/1.1 200"):
        bad.append("another client got no answer")
        break
    slowest = max(slowest, time.time() - t)
    time.sleep(0.05)
if slowest > 3:
    bad.append(f"another client waited {slowest:.1f} s")
kept = N - len(lost)
if not KEEP // 2 <= kept <= KEEP:
    bad.append(f"{kept} of {N} connections are still open, not {KEEP}")
last = clients[-1].recv(4096)
if not last.startswith(b"HTTP/1.1 413"):
    bad.append(f"the newest client did not get its answer: {last!r}")
get("/stop")
try:
    ms = int(server.communicate(timeout=20)[0])
    if ms > 1500:
        bad.append(f"http.stop took {ms} ms")
except subprocess.TimeoutExpired:
    server.kill()
    bad.append("http.stop waits for the clients")
over.set()
sender.join()
for b in bad:
    print("FAIL late clients" + (" (TLS)" if tls else "") + ":", b)
sys.exit(bool(bad))
