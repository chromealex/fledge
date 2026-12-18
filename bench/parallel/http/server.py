# The http workload in Python: THREADS processes (multiprocessing, fork) sharing one listening socket, each an
# asyncio event loop with a minimal HTTP/1.1 keep-alive protocol (the GIL rules out threads). Usage: server.py PORT
import asyncio, multiprocessing, os, socket, sys

RESPONSE = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 13\r\n\r\nHello, World!"


class Http(asyncio.Protocol):
    def connection_made(self, transport):
        self.transport, self.buf = transport, b""

    def data_received(self, data):
        self.buf += data
        n = self.buf.count(b"\r\n\r\n")
        if n:
            self.buf = self.buf[self.buf.rindex(b"\r\n\r\n") + 4:]
            self.transport.write(RESPONSE * n)


async def serve(sock):
    server = await asyncio.get_running_loop().create_server(Http, sock=sock)
    await server.serve_forever()


def run(sock):
    asyncio.run(serve(sock))


if __name__ == "__main__":
    sock = socket.create_server(("127.0.0.1", int(sys.argv[1])), backlog=1024)
    ctx = multiprocessing.get_context("fork")
    procs = [ctx.Process(target=run, args=(sock,)) for _ in range(int(os.environ.get("THREADS", "28")))]
    for p in procs:
        p.start()
    for p in procs:
        p.join()
