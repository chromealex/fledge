"""Connections that the other side closes, programs that are started, and output that nobody reads.
Usage: peer.py PROGRAM [CERT KEY], the program built from peer.fdg; with a certificate also over TLS."""
import base64, hashlib, os, signal, socket, ssl, struct, subprocess, sys, tempfile, threading, time

prog, cert = sys.argv[1], sys.argv[2:4]
bad = []
ctx = None
if cert:
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(*cert)


def default():  # as from a shell; Python and CI change it for the programs they start
    # A background shell job can inherit ignored SIGINT. Start the peer as a foreground program.
    for sig in (signal.SIGPIPE, signal.SIGINT, signal.SIGTERM):
        signal.signal(sig, signal.SIG_DFL)
    signal.pthread_sigmask(signal.SIG_SETMASK, [])


def start(*args, **kw):
    env = dict(os.environ, **({"SSL_CERT_FILE": cert[0]} if cert else {}))
    return subprocess.Popen([prog, *map(str, args)], preexec_fn=default, env=env, **kw)


def reset(s):
    """closes with a reset"""
    s.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
    s.close()


def head(s):
    b = b""
    while b"\r\n\r\n" not in b:
        d = s.recv(4096)
        if not d:
            break
        b += d
    return b


def said(code):
    return f"ended by {signal.Signals(-code).name}" if code < 0 else f"ended with {code}"


def listen(talk, tls):
    """a server on a port of its own: talk(socket), then a reset"""
    l = socket.create_server(("127.0.0.1", 0))

    def loop():
        while True:
            try:
                c, _ = l.accept()
            except OSError:
                return
            try:
                c.settimeout(20)
                if tls:
                    c = ctx.wrap_socket(c, server_side=True)
                talk(c)
                reset(c)
            except OSError:
                c.close()

    threading.Thread(target=loop, daemon=True).start()
    return l.getsockname()[1]


def upgrade(c):
    h = head(c)
    key = [x.split(b":")[1].strip() for x in h.split(b"\r\n") if x.lower().startswith(b"sec-websocket-key")][0]
    a = base64.b64encode(hashlib.sha1(key + b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest())
    c.sendall(b"HTTP/1.1 101 x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: " + a + b"\r\n\r\n")
    c.recv(100000)


def ends(name, *args):
    p = start(*args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        out, err = p.communicate(timeout=120)
    except subprocess.TimeoutExpired:
        p.kill()
        out, err = p.communicate()
        err = b"it still runs after 120 s " + err
    if p.returncode or out.strip() != b"still here":
        bad.append(f"{name}: {said(p.returncode)}: {(out + err)[:300]!r}")


# clients
for tls in [False, True] if cert else [False]:
    s = "s" if tls else ""
    ends(f"ws{s} client", "client", f"ws{s}://localhost:{listen(upgrade, tls)}/")
    ends(f"http{s} client", "post", f"http{s}://localhost:{listen(head, tls)}/")

# servers: clients that go away in the middle of a large answer
def free():
    with socket.create_server(("127.0.0.1", 0)) as s:
        return s.getsockname()[1]


ws = b"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
trust = ssl.create_default_context(cafile=cert[0]) if cert else None


def servers(s, tries=3):
    wp, hp = free(), free()
    errors = tempfile.TemporaryFile()
    p = start("serve_tls", wp, hp, *cert, stderr=errors) if s else start("serve", wp, hp, stderr=errors)

    def ended():
        errors.seek(0)
        return f"{said(p.returncode)}: {errors.read()[-600:]!r}"

    end = time.time() + 120
    while time.time() < end and p.poll() is None:
        try:
            socket.create_connection(("127.0.0.1", hp), timeout=1).close()
            break
        except OSError:
            time.sleep(0.1)
    if p.poll() is not None:
        if tries > 1 and "Address already in use" in ended():  # somebody took the port since free()
            return servers(s, tries - 1)
        bad.append(f"http{s} server: did not start, ports {wp} and {hp}: {ended()}")
        return
    for name, port, req in [(f"http{s} server", hp, b"GET / HTTP/1.1\r\nHost: x\r\n\r\n"), (f"ws{s} server", wp, ws)]:
        got = 0
        for i in range(20):
            if p.poll() is not None:
                break
            try:
                c = socket.create_connection(("127.0.0.1", port), timeout=10)
                if s:
                    c = trust.wrap_socket(c, server_hostname="localhost")
                c.sendall(req)
                got += len(c.recv(1000)) > 0
                reset(c) if i % 2 else c.close()
            except OSError:
                pass
            time.sleep(0.05)
        if p.poll() is not None:
            bad.append(f"{name}: after a client went away {ended()}")
            return
        if got < 20:
            bad.append(f"{name}: only {got} of 20 clients got an answer")
    p.kill()
    p.wait()


servers("")
if cert:
    servers("s")

# children have the default effect and block nothing, whatever the program does for itself
if cert:
    url = f"https://localhost:{listen(head, True)}/"
else:
    url = f"http://localhost:{listen(head, False)}/"
for sig in ["PIPE", "TERM", "INT"]:
    p = start("children", "/bin/sh", f"kill -{sig} $$; echo {sig} ignored or blocked", url, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    out, err = p.communicate(timeout=120)
    if p.returncode or out.strip():
        bad.append(f"children: {said(p.returncode)}: {(out + err)[:300]!r}")

# the output of the program is another matter: when nobody reads it, the program ends
p = start("output", url, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
p.stdout.read(10)
p.stdout.close()
try:
    if p.wait(timeout=60) != -signal.SIGPIPE:
        bad.append(f"output that nobody reads: {said(p.returncode)}, not by SIGPIPE")
except subprocess.TimeoutExpired:
    p.kill()
    bad.append("output that nobody reads: the program goes on")

for b in bad:
    print("FAIL", b)
sys.exit(bool(bad))
