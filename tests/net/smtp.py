"""A small SMTP server for tests/net.sh: accepts mail and writes each message to DIR/N.eml.
Usage: smtp.py PORT DIR [CERT KEY starttls|smtps]. Refuses the recipient nobody@... and the login user `bad`.
With a certificate it offers STARTTLS, or (smtps) speaks TLS from the start; a message that came over TLS is
written with the line TLS first."""
import socketserver, sys, os, base64, ssl

PORT, DIR = int(sys.argv[1]), sys.argv[2]
TLS = None
MODE = sys.argv[5] if len(sys.argv) > 5 else ""
if len(sys.argv) > 4:
    TLS = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    TLS.load_cert_chain(sys.argv[3], sys.argv[4])
count = [0]

class H(socketserver.StreamRequestHandler):
    def say(self, s):
        self.wfile.write(s.encode() + b"\r\n")
    def secure(self):
        self.connection = TLS.wrap_socket(self.connection, server_side=True)
        self.rfile = self.connection.makefile("rb")
        self.wfile = self.connection.makefile("wb", buffering=0)
        self.tls = True
    def handle(self):
        self.tls = False
        if MODE == "smtps":
            try:
                self.secure()
            except (ssl.SSLError, OSError):
                return
        self.say("220 test SMTP")
        rcpt, data = [], None
        while True:
            line = self.rfile.readline()
            if not line:
                return
            cmd = line.decode(errors="replace").strip()
            u = cmd.upper()
            if u.startswith("EHLO"):
                tls = b"250-STARTTLS\r\n" if TLS and MODE == "starttls" and not self.tls else b""
                self.wfile.write(b"250-test\r\n" + tls + b"250-AUTH PLAIN LOGIN\r\n250 8BITMIME\r\n")
            elif u == "STARTTLS" and TLS:
                self.say("220 go ahead")
                try:
                    self.secure()
                except (ssl.SSLError, OSError):
                    return
            elif u.startswith("HELO"):
                self.say("250 test")
            elif u.startswith("AUTH PLAIN"):
                parts = cmd.split()
                if len(parts) < 3:
                    self.say("334 ")
                    parts.append(self.rfile.readline().decode().strip())
                user = base64.b64decode(parts[2]).split(b"\0")[1]
                self.say("535 bad login" if user == b"bad" else "235 ok")
            elif u.startswith("MAIL FROM"):
                rcpt = []
                self.say("250 ok")
            elif u.startswith("RCPT TO"):
                if "nobody@" in cmd:
                    self.say("550 no such user")
                else:
                    rcpt.append(cmd[8:])
                    self.say("250 ok")
            elif u == "DATA":
                self.say("354 go on")
                buf = b""
                while True:
                    l = self.rfile.readline()
                    if l in (b".\r\n", b""):
                        break
                    buf += l
                count[0] += 1
                with open(os.path.join(DIR, f"{count[0]}.eml"), "wb") as f:
                    f.write((b"TLS\r\n" if self.tls else b"") + b"RCPT " + ",".join(rcpt).encode() + b"\r\n" + buf)
                self.say("250 queued")
            elif u == "QUIT":
                self.say("221 bye")
                return
            else:
                self.say("250 ok")

class S(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    def handle_error(self, request, address):
        pass  # the probe of tests/net.sh that only connects
S(("127.0.0.1", PORT), H).serve_forever()
