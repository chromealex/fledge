#!/usr/bin/env python3
"""cancel(t) while http waits: cancel.py PROGRAM [NAME=VALUE], the built cancel.fdg. A server that is silent, or stops in the
middle of an answer, holds the task no longer; a stream that a cancelled task was reading can be read on by another."""
import os, re, socket, subprocess, sys, threading, time

curl = len(sys.argv) > 2
l = socket.socket()
l.bind(("127.0.0.1", 0))
l.listen(20)


def serve(c):
    path = c.recv(4096).split()[1]
    head = b"HTTP/1.1 200 OK\r\n"
    if path == b"/half":
        c.sendall(head + b"Content-Length: 100\r\n\r\nabc")
    if path in (b"/half", b"/silent"):
        time.sleep(15)
    elif path == b"/ok":
        c.sendall(head + b"Content-Length: 2\r\n\r\nok")
    elif path == b"/slow":  # the first part of the size line of a chunk comes before the request to stop, the rest after it
        c.sendall(head + b"Transfer-Encoding: chunked\r\n\r\n1\r\na\r\n")
        time.sleep(0.2)
        c.sendall(b"1\r\nb\r\n0")
        time.sleep(1.5)
        c.sendall(b"1\r\nc\r\n0\r\nx: y\r\n\r\n")
    c.close()


def accept():
    while True:
        threading.Thread(target=serve, args=(l.accept()[0],), daemon=True).start()


threading.Thread(target=accept, daemon=True).start()
env = dict(os.environ, **dict(a.split("=", 1) for a in sys.argv[2:]))
r = subprocess.run([sys.argv[1], str(l.getsockname()[1])], capture_output=True, text=True, timeout=60, env=env)
got = r.stdout.splitlines()
late = [int(m) for m in re.findall(r" after (\d+) ms", r.stdout)]
want = ["silent: cancelled", "half: cancelled", "before: cancelled", "stream: ab|cancelled", "rest: c|end", "ok: got 200"]
if [re.sub(r" after .*", "", x) for x in got] != want or r.returncode:
    sys.exit(f"FAIL cancel: {got} {r.stderr[:500]}")
if max(late) > (3000 if curl else 1000):  # at once; libcurl asks about once a second
    sys.exit(f"FAIL cancel: the waits ended late: {late} ms")
