#!/usr/bin/env python3
"""The threads of servers: threads.py WAIT THREADS, the built programs of wait.fdg and threads.fdg.
1. `main` waits on a channel for what a handler will send: no deadlock (FDG1020) before anyone has connected, nor
   after the first connection is gone.
2. A thread that ends gives its memory back: 2000 more of them cost little."""
import base64, os, socket, subprocess, sys, time

os.environ["FLEDGE_HTTP_THREADS"] = "2"  # the same on every machine

wait, threads = sys.argv[1:3]
bad = 0


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def say(kind, port, text):
    until = time.time() + 60  # macOS checks a new program at its first start, which takes seconds on a busy machine
    while True:
        try:
            s = socket.create_connection(("127.0.0.1", port), timeout=5)
            break
        except OSError:
            if time.time() > until:
                sys.exit(f"FAIL {kind}: nobody listens on port {port}")
            time.sleep(0.05)
    with s:
        if kind == "http":
            s.sendall(f"GET /{text} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n".encode())
            while s.recv(4096):
                pass
            return
        key = base64.b64encode(os.urandom(16)).decode()
        s.sendall(f"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        head = b""
        while b"\r\n\r\n" not in head:
            head += s.recv(4096)
        mask = b"\1\2\3\4"
        s.sendall(bytes([0x81, 0x80 | len(text)]) + mask + bytes(c ^ mask[i % 4] for i, c in enumerate(text.encode())))
        try:
            while s.recv(4096):
                pass
        except OSError:
            pass


for kind in "http", "websocket":
    port = free_port()
    p = subprocess.Popen([wait, kind, str(port)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    time.sleep(0.5)
    for text in "one", "two":
        if p.poll() is None:
            say(kind, port, text)
            time.sleep(0.5)
    try:
        out = p.communicate(timeout=10)[0].split("\n")[:2]
    except subprocess.TimeoutExpired:
        p.kill()
        out = ["it did not end"]
    slash = "/" if kind == "http" else ""
    if out != [f"{kind} {slash}one", f"{kind} {slash}two"]:
        print(f"FAIL {kind}: main waits for its handlers: {out}")
        bad = 1

try:
    import resource
except ImportError:  # Windows
    sys.exit(bad)


def peak(kind, n):
    """KB; in a process of its own, since the system keeps only the highest of all children"""
    code = "import resource,subprocess,sys; subprocess.run(sys.argv[1:], check=True); print(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)"
    out = subprocess.run([sys.executable, "-c", code, threads, kind, str(n)], capture_output=True, text=True, timeout=120)
    if out.returncode:
        print(f"FAIL {kind} {n}: {(out.stdout + out.stderr)[-400:]}")
        sys.exit(1)
    return int(out.stdout.split()[-1]) // (1024 if sys.platform == "darwin" else 1)


for kind in "http", "websocket":
    a, b = peak(kind, 50), peak(kind, 2050)
    if b - a > 10000:  # about 35000 when they kept it
        print(f"FAIL {kind}: 2000 more rounds cost {b - a} KB ({a} to {b}): threads that end keep memory")
        bad = 1
sys.exit(bad)
