"""RFC 9112 framing and request smuggling against tests/net/server.fdg. Usage: conformance.py PORT TIMEOUT_PORT
PORT: a server with the default limits; TIMEOUT_PORT: header and body timeout 1 s, idle 2 s, max body 1000."""
import re, select, socket, sys, time

PORT, TPORT = int(sys.argv[1]), int(sys.argv[2])
bad = []

def talk(data, port=PORT, wait=0.5, chunks=None, pause=0.05):
    """Sends data (or the chunks one by one), then reads until the server closes or is quiet for `wait` s.
    Gives the bytes and whether the server closed the connection."""
    s = socket.create_connection(("127.0.0.1", port), timeout=5)
    out, closed = b"", False
    try:
        for part in (chunks or [data]):
            s.sendall(part)
            # between chunks it also reads: a server that has answered an error closes 2 s later, and what the client
            # sends after that is answered with a reset, which on Windows throws away an answer that was not read yet
            end = time.time() + pause
            while chunks and not closed and (left := end - time.time()) > 0:
                if select.select([s], [], [], left)[0]:
                    d = s.recv(65536)
                    out += d
                    closed = not d
            if closed:
                break
    except OSError:
        pass
    s.settimeout(wait)
    try:
        while True:
            d = s.recv(65536)
            if not d:
                closed = True
                break
            out += d
    except socket.timeout:
        pass
    except (ConnectionResetError, ConnectionAbortedError):  # Windows has both for a reset
        closed = True
    s.close()
    return out, closed

def status_lines(out):
    return re.findall(rb"HTTP/1\.1 \d\d\d", out)

def want(name, req, status, body=None, closed=None, answers=1, **kw):
    out, c = talk(req, **kw)
    st = status_lines(out)
    if len(st) != answers or not st[0].startswith(b"HTTP/1.1 %d" % status):
        bad.append(f"{name}: want {answers} answer(s), the first {status}; got {st} in {out[:200]!r}")
    elif body is not None and body not in out:
        bad.append(f"{name}: no {body!r} in {out[:300]!r}")
    elif closed is not None and c != closed:
        bad.append(f"{name}: connection {'not ' if closed else ''}closed")

H = b"Host: x\r\n"
# ---- request smuggling: framing the server cannot trust is 400 (or 501), and the connection closes ----
want("CL.TE", b"POST / HTTP/1.1\r\n" + H + b"Content-Length: 13\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\nGET /smuggled HTTP/1.1\r\n" + H + b"\r\n", 400, closed=True)
want("TE.CL", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding: chunked\r\nContent-Length: 3\r\n\r\n8\r\nSMUGGLED\r\n0\r\n\r\n", 400, closed=True)
want("TE.TE xchunked", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding: xchunked\r\n\r\n", 501, closed=True)
want("TE.TE space before colon", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding : chunked\r\n\r\n", 400, closed=True)
want("TE.TE second header", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding: chunked\r\nTransfer-Encoding: x\r\n\r\n", 501, closed=True)
want("TE.TE chunked twice", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding: chunked, chunked\r\n\r\n0\r\n\r\n", 400, closed=True)
want("TE.TE chunked not last", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding: chunked, gzip\r\n\r\n", 501, closed=True)
want("TE.TE gzip, chunked", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding: gzip, chunked\r\n\r\n", 501, closed=True)
want("TE.TE quoted", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding: \"chunked\"\r\n\r\n", 400, closed=True)
want("TE.TE vertical tab", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding:\x0bchunked\r\n\r\n", 400, closed=True)
want("TE.TE bare LF before", b"POST / HTTP/1.1\r\n" + H + b"X: y\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n", 400, closed=True)
want("TE.TE obs-fold", b"POST / HTTP/1.1\r\n" + H + b"X: y\r\n Transfer-Encoding: chunked\r\n\r\n0\r\n\r\n", 400, closed=True)
want("TE.TE empty", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding:\r\n\r\n", 400, closed=True)
want("TE in HTTP/1.0", b"POST / HTTP/1.0\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n", 400, closed=True)
want("TE upper case", b"POST /u HTTP/1.1\r\n" + H + b"Transfer-Encoding: CHUNKED\r\n\r\n1\r\na\r\n0\r\n\r\n", 200, body=b"POST /u 1")
want("TE tab", b"POST /t HTTP/1.1\r\n" + H + b"Transfer-Encoding:\tchunked\r\n\r\n1\r\na\r\n0\r\n\r\n", 200, body=b"POST /t 1")
# ---- Content-Length ----
want("CL list", b"POST / HTTP/1.1\r\n" + H + b"Content-Length: 3, 3\r\n\r\nabc", 400, closed=True)
want("CL plus", b"POST / HTTP/1.1\r\n" + H + b"Content-Length: +3\r\n\r\nabc", 400, closed=True)
want("CL hex", b"POST / HTTP/1.1\r\n" + H + b"Content-Length: 0x3\r\n\r\nabc", 400, closed=True)
want("CL two values", b"POST / HTTP/1.1\r\n" + H + b"Content-Length: 0\r\nContent-Length: 3\r\n\r\nabc", 400, closed=True)
want("CL same twice", b"POST /s HTTP/1.1\r\n" + H + b"Content-Length: 3\r\nContent-Length: 3\r\n\r\nabc", 200, body=b"POST /s 3")
want("CL spaces", b"POST /s HTTP/1.1\r\n" + H + b"Content-Length:   3  \r\n\r\nabc", 200, body=b"POST /s 3")
want("CL huge", b"POST / HTTP/1.1\r\n" + H + b"Content-Length: 99999999999999999999999\r\n\r\n", 413, closed=True)
# ---- header names and values ----
for name, line in [("space in name", b"X Y: a"), ("paren in name", b"X(: a"), ("empty name", b": a"), ("NUL in name", b"X\x00: a"),
                   ("DEL in name", b"X\x7f: a"), ("no colon", b"X-Y"), ("NUL in value", b"X: a\x00b"), ("CR in value", b"X: a\rb"),
                   ("obs-fold", b"X: a\r\n b"), ("tab first", b"\tX: a")]:
    want(name, b"GET / HTTP/1.1\r\n" + H + line + b"\r\n\r\n", 400, closed=True)
want("obs-text value", b"GET / HTTP/1.1\r\n" + H + b"X-A: \xe4\xf6\r\n\r\n", 200, body=b"GET / 0 \xe4\xf6")
want("repeated header joined", b"GET / HTTP/1.1\r\n" + H + b"X-A: 1\r\nx-a: 2\r\n\r\n", 200, body=b"GET / 0 1, 2")
# ---- Host (RFC 9112 3.2) ----
want("no host", b"GET / HTTP/1.1\r\n\r\n", 400, closed=True)
want("two hosts", b"GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n", 400, closed=True)
want("bad host", b"GET / HTTP/1.1\r\nHost: a/b\r\n\r\n", 400, closed=True)
want("HTTP/1.0 without host", b"GET /old HTTP/1.0\r\n\r\n", 200, body=b"GET /old 0", closed=True)
# ---- request line and targets (RFC 9112 3) ----
for name, line in [("two spaces", b"GET  / HTTP/1.1"), ("space at end", b"GET / HTTP/1.1 "), ("tab in target", b"GET /a\tb HTTP/1.1"),
                   ("lower case version", b"GET / http/1.1"), ("no version", b"GET /"), ("bad method", b"G(T / HTTP/1.1"),
                   ("relative target", b"GET a/b HTTP/1.1"), ("star for GET", b"GET * HTTP/1.1"), ("user in URL", b"GET http://u@h/ HTTP/1.1")]:
    want(name, line + b"\r\n" + H + b"\r\n", 400, closed=True)
want("bare LF request line", b"GET / HTTP/1.1\n" + H + b"\r\n", 400, closed=True)
want("HTTP/2.0", b"GET / HTTP/2.0\r\n" + H + b"\r\n", 505, closed=True)
want("absolute form", b"GET http://example.com:8/host?q=1 HTTP/1.1\r\nHost: other\r\n\r\n", 200, body=b"example.com:8 /host?q=1 /host")
want("absolute form, no path", b"GET http://example.com?x HTTP/1.1\r\nHost: other\r\n\r\n", 200, body=b"GET /?x 0")
want("OPTIONS *", b"OPTIONS * HTTP/1.1\r\n" + H + b"\r\n", 200, body=b"OPTIONS * 0")
want("CONNECT", b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n", 501, closed=True)
# ---- chunked bodies ----
C = b"POST /c HTTP/1.1\r\n" + H + b"Transfer-Encoding: chunked\r\n\r\n"
want("chunk size too long", C + b"ffffffffffffffffff\r\n", 400, closed=True)
want("chunk size overflow", C + b"10000000000000001\r\na\r\n0\r\n\r\n", 400, closed=True)
want("chunk larger than the limit", C + b"7fffffffffffffff\r\n", 413, closed=True)
want("chunk 0x", C + b"0x3\r\nabc\r\n0\r\n\r\n", 400, closed=True)
want("chunk negative", C + b"-3\r\nabc\r\n0\r\n\r\n", 400, closed=True)
want("chunk bare LF", C + b"3\nabc\n0\n\n", 400, closed=True)
for name, line, status in [("spaces", b"3" + b" " * 4095, 200), ("too many spaces", b"3" + b" \t" * 2048, 400),
                           ("extension", b"3;" + b"x" * 4094, 200), ("too long extension", b"3;" + b"x" * 4095, 400)]:
    r = C + line + b"\r\nabc\r\n0\r\n\r\n"
    want("chunk line, " + name, r, status)
    for cut in (len(C) + 4096, len(C) + 4097, len(C) + 4098):
        want(f"chunk line, {name}, in two parts", b"", status, chunks=[r[:cut], r[cut:]])
want("chunk data too long", C + b"3\r\nabcX\r\n0\r\n\r\n", 400, closed=True)
want("chunk extension bare LF", C + b"3;a=b\nc\r\nabc\r\n0\r\n\r\n", 400, closed=True)
want("chunk extension", C + b"3 ;a=\"b c\"\r\nabc\r\n0;z\r\n\r\n", 200, body=b"POST /c 3")
want("chunk trailer", C + b"3\r\nabc\r\n0\r\nX-T: 1\r\n\r\n", 200, body=b"POST /c 3")
want("chunk bad trailer", C + b"3\r\nabc\r\n0\r\nX T: 1\r\n\r\n", 400, closed=True)
want("chunked then pipelined", C + b"3\r\nabc\r\n0\r\n\r\nGET /next HTTP/1.1\r\n" + H + b"\r\n", 200, answers=2, body=b"GET /next 0")
# ---- connections ----
want("error closes", b"GET / HTTP/1.1\r\n" + H + b"X\x00: y\r\n\r\nGET /second HTTP/1.1\r\n" + H + b"\r\n", 400, closed=True)
want("HTTP/1.0 keep-alive", b"GET /a HTTP/1.0\r\nConnection: keep-alive\r\n\r\nGET /b HTTP/1.0\r\n\r\n", 200, answers=2, body=b"GET /b 0", closed=True)
out, _ = talk(b"GET /a HTTP/1.0\r\nConnection: keep-alive\r\n\r\n")
if b"Connection: keep-alive" not in out:
    bad.append(f"HTTP/1.0 keep-alive: no Connection: keep-alive in {out[:200]!r}")
want("HTTP/1.1 close", b"GET /a HTTP/1.1\r\n" + H + b"Connection: close\r\n\r\nGET /b HTTP/1.1\r\n" + H + b"\r\n", 200, closed=True)
want("HTTP/1.1 keeps open", b"GET /a HTTP/1.1\r\n" + H + b"\r\n", 200, closed=False)
want("half close", b"GET /h HTTP/1.1\r\n" + H + b"\r\n", 200, body=b"GET /h 0")
# answers to a client that shuts down its sending side right after the request
s = socket.create_connection(("127.0.0.1", PORT), timeout=5)
s.sendall(b"GET /half HTTP/1.1\r\n" + H + b"\r\n")
s.shutdown(socket.SHUT_WR)
got = b""
while True:
    d = s.recv(65536)
    if not d:
        break
    got += d
s.close()
if b"GET /half 0" not in got:
    bad.append(f"half close: no answer before the close: {got[:200]!r}")
# an answer larger than the output limit (1 MB) pauses reading; then the next request on the connection, its head
# and body sent apart as libcurl does, must be answered (it once waited forever: reading and writing were both off)
s = socket.create_connection(("127.0.0.1", PORT), timeout=5)
f = s.makefile("rb")
def answer():
    line, n = f.readline(), 0
    while True:
        h = f.readline()
        if h == b"\r\n":
            break
        if h.lower().startswith(b"content-length:"):
            n = int(h.split(b":")[1])
    return line, f.read(n)
try:
    for i in range(20):
        s.sendall(b"GET /big HTTP/1.1\r\n" + H + b"\r\n")
        line, body = answer()
        if len(body) != 3000000:
            bad.append(f"big answer {i}: {line!r} {len(body)} bytes"); break
        s.sendall(b"POST /p HTTP/1.1\r\n" + H + b"Content-Length: 1000000\r\n\r\n")
        s.sendall(b"a" * 1000000)
        line, body = answer()
        if body != b"POST /p 1000000 -":
            bad.append(f"after a big answer {i}: {line!r} {body[:80]!r}"); break
except OSError as e:
    bad.append(f"after a big answer: {e}")
s.close()
# ---- limits and timeouts (the second server) ----
want("body over max_body", b"POST / HTTP/1.1\r\n" + H + b"Content-Length: 1001\r\n\r\n", 413, port=TPORT, closed=True)
want("chunks over max_body", b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding: chunked\r\n\r\n3e9\r\n" + b"a" * 1001 + b"\r\n0\r\n\r\n", 413, port=TPORT, closed=True)
r = b"POST / HTTP/1.1\r\n" + H + b"Transfer-Encoding: chunked\r\n\r\n"
for n, status in ((650, 200), (680, 413)): # at most 2 * max_body + 64 KB on the wire: 67536 bytes
    b = r + (b"1;" + b"x" * 95 + b"\r\na\r\n") * n + b"0\r\n\r\n"
    want(f"{n} chunks with extensions", b, status, port=TPORT)
    want(f"{n} chunks with extensions, in parts", b"", status, port=TPORT, chunks=[b[i:i + 9000] for i in range(0, len(b), 9000)], pause=0.02)
t = time.time()
want("slow head", b"", port=TPORT, chunks=[b"GET / HTTP/1.1\r\n"] + [b"X-%d: y\r\n" % i for i in range(20)], pause=0.2, wait=3, status=408, closed=True)
if time.time() - t > 6:
    bad.append("slow head: the 408 came late")
want("slow body", b"POST / HTTP/1.1\r\n" + H + b"Content-Length: 10\r\n\r\nabc", port=TPORT, wait=4, status=408, closed=True)
out, closed = talk(b"", port=TPORT, wait=4)
if out or not closed:
    bad.append(f"silent connection: want a close without answer, got {out[:100]!r} closed={closed}")
out, closed = talk(b"GET /k HTTP/1.1\r\n" + H + b"\r\n", port=TPORT, wait=5)
if b"GET /k 0" not in out or not closed:
    bad.append(f"idle keep-alive: want an answer, then a close: {out[:100]!r} closed={closed}")
# a client that goes on sending after the answer, longer than the 2 s of silence, and reads only then, still gets it
for name, req, code in [("413", b"Content-Length: 100000\r\n\r\n", b"413"), ("400", b"Content-Length: x\r\n\r\n", b"400")]:
    s = socket.create_connection(("127.0.0.1", TPORT), timeout=5)
    try:
        s.sendall(b"POST / HTTP/1.1\r\n" + H + req)
        for i in range(16):
            time.sleep(0.25)
            s.sendall(b"a" * 100)
        got = s.recv(65536)
    except OSError as e:
        got = repr(e).encode()
    s.close()
    if code not in got[:20]:
        bad.append(f"{name} while the client sends for 4 s: {got[:100]!r}")
# a slow but steady body is fine: each part comes before the body timeout
want("steady body", b"", port=TPORT, chunks=[b"POST /st HTTP/1.1\r\n" + H + b"Content-Length: 6\r\n\r\n"] + [b"ab"] * 3, pause=0.5, status=200, body=b"POST /st 6")

for b in bad:
    print("FAIL", b)
sys.exit(1 if bad else 0)
