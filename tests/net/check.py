"""Raw HTTP/1.1 against tests/net/server.fdg: what curl never sends. Usage: check.py PORT"""
import socket, sys, threading, time

PORT = int(sys.argv[1])
bad = []

def talk(data, wait=0.3, chunks=None):
    s = socket.create_connection(("127.0.0.1", PORT), timeout=5)
    for part in (chunks or [data]):
        s.sendall(part)
        if chunks:
            time.sleep(0.05)
    s.settimeout(wait)
    out = b""
    try:
        while True:
            d = s.recv(65536)
            if not d:
                break
            out += d
    except socket.timeout:
        pass
    s.close()
    return out

def want(name, got, *parts):
    for p in parts:
        if p not in got:
            bad.append(f"{name}: no {p!r} in {got[:300]!r}")
            return

want("simple", talk(b"GET /a?b=1 HTTP/1.1\r\nHost: x\r\nX-A: 7\r\n\r\n"), b"HTTP/1.1 200 OK", b"GET /a?b=1 0 7", b"Content-Length: 14")
r = talk(b"GET /1 HTTP/1.1\r\nHost: x\r\n\r\nGET /2 HTTP/1.1\r\nHost: x\r\n\r\nPOST /3 HTTP/1.1\r\nHost: x\r\nContent-Length: 3\r\n\r\nabc")
want("pipelined", r, b"GET /1 0", b"GET /2 0", b"POST /3 3")
if r.find(b"GET /1") > r.find(b"GET /2") or r.find(b"GET /2") > r.find(b"POST /3"):
    bad.append("pipelined: answers out of order")
want("trickled", talk(b"", chunks=[b"PO", b"ST /t HTTP/1.1\r\nHost: x\r\nCont", b"ent-Length: 5\r\n\r\nab", b"cde"]), b"POST /t 5")
want("chunked", talk(b"POST /c HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\n\r\n"), b"POST /c 5")
want("chunked in parts", talk(b"", chunks=[b"POST /c HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nab", b"cd\r\n0\r", b"\n\r\n"]), b"POST /c 4")
want("http/1.0 closes", talk(b"GET /old HTTP/1.0\r\n\r\n", wait=2), b"HTTP/1.1 200", b"Connection: close")
want("connection close", talk(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", wait=2), b"Connection: close")
want("100-continue", talk(b"", chunks=[b"PUT /e HTTP/1.1\r\nHost: x\r\nExpect: 100-continue\r\nContent-Length: 2\r\n\r\n", b"hi"]), b"100 Continue", b"PUT /e 2")
r = talk(b"HEAD /h HTTP/1.1\r\nHost: x\r\n\r\n")
want("head", r, b"Content-Length: 11")
if not r.endswith(b"\r\n\r\n"):
    bad.append("head: has a body")
want("bad line", talk(b"NONSENSE\r\n\r\n"), b"400 Bad Request")
want("bad version", talk(b"GET / HTTP/2.0\r\nHost: x\r\n\r\n"), b"505")
want("newer minor version", talk(b"GET /m HTTP/1.7\r\nHost: x\r\n\r\n"), b"200 OK", b"GET /m 0")
want("bad length", talk(b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: -3\r\n\r\n"), b"400")
want("two lengths", talk(b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 3\r\nContent-Length: 4\r\n\r\nabcd"), b"400")
want("length and chunked", talk(b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 3\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"), b"400")
want("gzip encoding", talk(b"POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: gzip\r\n\r\n"), b"501")
want("space before colon", talk(b"GET / HTTP/1.1\r\nHost : x\r\n\r\n"), b"400")
want("huge header", talk(b"GET / HTTP/1.1\r\nHost: x\r\nX-Big: " + b"a" * 70000 + b"\r\n\r\n", wait=1), b"431")
want("huge body", talk(b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 999999999\r\n\r\n"), b"413")
want("crash", talk(b"GET /crash HTTP/1.1\r\nHost: x\r\n\r\n"), b"500 Internal Server Error")
want("recursion", talk(b"GET /deep HTTP/1.1\r\nHost: x\r\n\r\n", wait=3), b"500 Internal Server Error")
# and again on every thread: on macOS the second overflow of a thread killed the server
import http.client
for k in range(40):
    try:
        c = http.client.HTTPConnection("127.0.0.1", PORT, timeout=10)
        c.request("GET", "/deep", headers={"Connection": "close"})
        status = c.getresponse().status
        c.close()
    except (OSError, http.client.HTTPException) as e:
        status = repr(e)
    if status != 500:
        want(f"recursion {k + 2}", str(status).encode(), b"500")
        break
want("after errors", talk(b"GET /fine HTTP/1.1\r\nHost: x\r\n\r\n"), b"GET /fine 0")

# many clients at once, each with several requests on its connection
ok = [0]
lock = threading.Lock()
def client(i):
    s = socket.create_connection(("127.0.0.1", PORT), timeout=10)
    f = s.makefile("rb")
    for k in range(20):
        s.sendall(b"GET /c%d/%d HTTP/1.1\r\nHost: x\r\n\r\n" % (i, k))
        line = f.readline()
        n = 0
        while True:
            h = f.readline()
            if h == b"\r\n":
                break
            if h.lower().startswith(b"content-length:"):
                n = int(h.split(b":")[1])
        body = f.read(n)
        if line.startswith(b"HTTP/1.1 200") and body == b"GET /c%d/%d 0 -" % (i, k):
            with lock:
                ok[0] += 1
    s.close()
ts = [threading.Thread(target=client, args=(i,)) for i in range(64)]
for t in ts: t.start()
for t in ts: t.join()
if ok[0] != 64 * 20:
    bad.append(f"parallel: {ok[0]} of {64 * 20} answers right")

for b in bad:
    print("FAIL", b)
sys.exit(1 if bad else 0)
