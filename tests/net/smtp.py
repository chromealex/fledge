"""A small SMTP server for tests/net.sh: accepts mail and writes each message to DIR/N.eml.
Usage: smtp.py PORT DIR. Refuses the recipient nobody@... and the login user `bad`."""
import socketserver, sys, os, base64

PORT, DIR = int(sys.argv[1]), sys.argv[2]
count = [0]

class H(socketserver.StreamRequestHandler):
    def say(self, s):
        self.wfile.write(s.encode() + b"\r\n")
    def handle(self):
        self.say("220 test SMTP")
        rcpt, data = [], None
        while True:
            line = self.rfile.readline()
            if not line:
                return
            cmd = line.decode(errors="replace").strip()
            u = cmd.upper()
            if u.startswith("EHLO"):
                self.wfile.write(b"250-test\r\n250-AUTH PLAIN LOGIN\r\n250 8BITMIME\r\n")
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
                    f.write(b"RCPT " + ",".join(rcpt).encode() + b"\r\n" + buf)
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
