"""The benchmark server in Python: asyncio streams (one thread), HTTP/1.1 keep-alive. Usage: server.py PORT"""
import asyncio, json, sys
from urllib.parse import urlsplit, parse_qs

async def handle(reader, writer):
    try:
        while True:
            head = await reader.readuntil(b"\r\n\r\n")
            line = head.split(b"\r\n", 1)[0].decode()
            method, target, _ = line.split(" ")
            u = urlsplit(target)
            if u.path == "/items":
                n = int(parse_qs(u.query).get("n", ["10"])[0])
                body = json.dumps([{"id": i, "name": f"item {i}", "price": i * 1.5, "tags": ["a", "b"]} for i in range(n)]).encode()
                kind = b"application/json"
            else:
                body, kind = b"Hello, World!", b"text/plain"
            writer.write(b"HTTP/1.1 200 OK\r\nContent-Type: " + kind + b"\r\nContent-Length: " + str(len(body)).encode() + b"\r\n\r\n" + body)
            await writer.drain()
    except (asyncio.IncompleteReadError, ConnectionError):
        writer.close()

async def main():
    s = await asyncio.start_server(handle, "0.0.0.0", int(sys.argv[1]), backlog=1024)
    await s.serve_forever()

asyncio.run(main())
