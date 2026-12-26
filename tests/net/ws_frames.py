"""Frames that a client of RFC 6455 would not send, and what the server of tests/net/ws_server.fdg closes with:
ws_frames.py PORT."""
import os, socket, struct, sys

bad = 0


def frame(op, data, fin=1, length=None):
    n = len(data) if length is None else length
    head = bytes([fin << 7 | op]) + (bytes([128 | n]) if n < 126 else bytes([255]) + struct.pack(">Q", n))
    key = os.urandom(4)
    return head + key + bytes(c ^ key[i % 4] for i, c in enumerate(data))


def answer(s):
    f = s.makefile("rb")
    op, n = f.read(2)
    data = f.read(n)
    return ("close", int.from_bytes(data[:2], "big")) if op == 0x88 else data.decode(errors="replace")


def check(what, want, *frames):
    global bad
    s = socket.create_connection(("127.0.0.1", int(sys.argv[1])))
    s.settimeout(20)
    s.sendall(b"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
              b"Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n")
    head = b""
    while not head.endswith(b"\r\n\r\n"):
        head += s.recv(1)
    s.sendall(b"".join(frames))
    got = answer(s)
    if got != want:
        bad = 1
        print(f"FAIL {what}: got {got!r}, want {want!r}")
    s.close()


TEXT, BINARY, CLOSE = 1, 2, 8
check("text", "GRüßE €😀", frame(TEXT, "grüße €😀".encode()))
check("a character in two parts", "é", frame(TEXT, b"\xc3", 0), frame(0, b"\xa9"))
for data in (b"\xff", b"abcdefgh\x80", b"\xc3", b"\xc0\xaf", b"\xe0\x80\xaf", b"\xed\xa0\x80", b"\xf4\x90\x80\x80", b"\xf0\x9f\x98"):
    check(f"text {data}", ("close", 1007), frame(TEXT, data))
check("text in parts", ("close", 1007), frame(TEXT, b"ok", 0), frame(0, b"\xff"))
check("too large", ("close", 1009), frame(BINARY, b"", length=17 << 20))
check("too large in parts", ("close", 1009), frame(BINARY, b"x", 0), frame(0, b"", length=16 << 20))
for code in (1000, 1001, 3000, 4999):
    check(f"close {code}", ("close", code), frame(CLOSE, struct.pack(">H", code) + b"bye"))
for code in (0, 999, 1005, 1006, 1015, 2999, 5000):
    check(f"close {code}", ("close", 1002), frame(CLOSE, struct.pack(">H", code)))
check("close of one byte", ("close", 1002), frame(CLOSE, b"x"))
check("close without a code", ("close", 0), frame(CLOSE, b""))
sys.exit(bad)
