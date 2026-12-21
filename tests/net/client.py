"""The http client against a raw server of answers that the Fledge server never gives: chunks with extensions and
trailers, HTTP/1.0, 100 Continue, a kept connection the server drops, redirects, compression, HEAD, silence.
Usage: client.py PROGRAM [env...], the program built from client.fdg; it gets the base URLs and prints ok."""
import gzip, os, socket, subprocess, sys, threading, time, zlib

def answer(status, body=b"", head=(), close=False):
    h = [f"HTTP/1.1 {status}"] + list(head)
    if body is not None:
        h.append(f"Content-Length: {len(body)}")
    if close:
        h.append("Connection: close")
    return ("\r\n".join(h) + "\r\n\r\n").encode() + (body or b"")

def read_request(f):
    line = f.readline()
    if not line:
        return None
    method, target, _ = line.decode().split(" ", 2)
    headers = {}
    while True:
        l = f.readline().decode()
        if l in ("\r\n", "\n", ""):
            break
        k, v = l.split(":", 1)
        headers[k.strip().lower()] = v.strip()
    body = b""
    if "content-length" in headers:
        body = f.read(int(headers["content-length"]))
    elif "chunked" in headers.get("transfer-encoding", ""):
        while True:
            n = int(f.readline().split(b";")[0], 16)
            if n == 0:
                f.readline()
                break
            body += f.read(n)
            f.readline()
    return method, target, headers, body

def serve(conn, port):
    f = conn.makefile("rb")
    try:
        while True:
            q = read_request(f)
            if not q:
                return
            method, target, headers, body = q
            path = target.split("?")[0]
            send = conn.sendall
            if path == "/echo":
                send(answer("200 OK", f"{method} {len(body)} {headers.get('authorization', '-')} {'z' if 'gzip' in headers.get('accept-encoding', '') else '-'}".encode()))
            elif path == "/chunked":
                send(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5;ext=1\r\nhello\r\n6\r\n world\r\n0\r\nX-Trailer: t\r\n\r\n")
            elif path == "/old":
                send(b"HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\nold body")
                return
            elif path == "/continue":
                send(b"HTTP/1.1 100 Continue\r\n\r\n" + answer("200 OK", b"ok"))
            elif path == "/once":  # kept, as far as the client knows, then dropped
                send(answer("200 OK", b"once"))
                return
            elif path in ("/r301", "/r302", "/r303", "/r307", "/r308"):
                send(answer(path[2:] + " Moved", b"moved", ["Location: /echo"]))
            elif path == "/other":
                send(answer("302 Found", b"", [f"Location: http://localhost:{port}/echo"]))
            elif path == "/loop":
                send(answer("302 Found", b"", ["Location: loop"]))
            elif path == "/gzip":
                z = gzip.compress(b"0123456789" * 50000)
                send(b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nTransfer-Encoding: chunked\r\n\r\n")
                for i in range(0, len(z), 1000):
                    part = z[i:i + 1000]
                    send(f"{len(part):x}\r\n".encode() + part + b"\r\n")
                send(b"0\r\n\r\n")
            elif path == "/deflate":
                send(answer("200 OK", zlib.compress(b"deflated " * 1000), ["Content-Encoding: deflate"]))
            elif path == "/head":
                send(answer("200 OK", None, ["Content-Length: 100"]) if method == "HEAD" else answer("200 OK", b"x" * 100))
            elif path == "/204":
                send(b"HTTP/1.1 204 No Content\r\n\r\n")
            elif path == "/silent":
                time.sleep(3)
                return
            elif path == "/pause":  # a part, then silence
                send(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nfirst\r\n")
                time.sleep(3)
                return
            else:
                send(answer("404 Not Found", b"no"))
    except (ConnectionError, OSError):
        pass
    finally:
        conn.close()

def main():
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("127.0.0.1", 0))
    s.listen(64)
    port = s.getsockname()[1]
    def loop():
        while True:
            c, _ = s.accept()
            threading.Thread(target=serve, args=(c, port), daemon=True).start()
    threading.Thread(target=loop, daemon=True).start()
    env = dict(os.environ)
    for kv in sys.argv[2:]:
        k, v = kv.split("=", 1)
        env[k] = v
    r = subprocess.run([sys.argv[1], f"http://127.0.0.1:{port}"] + (["curl"] if sys.argv[2:] else []), capture_output=True, text=True, timeout=120, env=env)
    out = r.stdout.strip().splitlines()
    if r.returncode != 0 or not out or out[-1] != "ok":
        print(f"client.fdg failed ({' '.join(sys.argv[2:])}): {r.stdout[-1500:]} {r.stderr[-1500:]}")
        sys.exit(1)

main()
