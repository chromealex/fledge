#!/usr/bin/env python3
"""Benchmark of the mail module: N messages to a local SMTP server (mail/sink.mjs, Node), each language over one
connection, as its library does it: Fledge and C with libcurl, Rust with lettre (pooled), Python smtplib, Ruby
Net::SMTP. Usage: bench.py [runs]"""
import os, shutil, socket, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from simple import FLEDGE, IS_MAC, fledge_builds, free_port, report, sh  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
runs = int(sys.argv[1]) if len(sys.argv) > 1 else 5
tmp = tempfile.mkdtemp()
src = os.path.join(HERE, "send.fdg")
sh(["cargo", "build", "--release", "-q"], cwd=os.path.join(HERE, "rust"))
fb = fledge_builds(src, tmp)
c = os.path.join(tmp, "send_c")
sh(["clang", "-O2", "-o", c, os.path.join(HERE, "send.c"), "-lcurl"])
rust = os.path.join(HERE, "rust", "target", "release", "send")
port = free_port()
sink = subprocess.Popen(["node", os.path.join(HERE, "sink.mjs"), str(port)])
for _ in range(100):
    try:
        socket.create_connection(("127.0.0.1", port), timeout=1).close(); break
    except OSError:
        time.sleep(0.05)
url = f"smtp://127.0.0.1:{port}"
subprocess.run([c, url, "2000"], capture_output=True)  # warms up the server (Node's JIT)
p = lambda name: os.path.join(HERE, name)
compiled = {
    "fledge --release": ([fb["fledge --release"], url], src, fb["fledge --release"]),
    "fledge": ([fb["fledge"], url], src, fb["fledge"]),
    "rust": ([rust, url], p("rust/src/send.rs"), rust),
    "c": ([c, url], p("send.c"), c),
}
interp = {
    "fledge run": ([FLEDGE, "run", src, url], src, None),
    "fledge interp": ([FLEDGE, "run", "--interpret", src, url], src, None),
    "python": ([sys.executable, p("send.py"), url], p("send.py"), None),
    "node": None, "bun": None, "php": None,  # no SMTP client in their standard libraries (PHP's mail() needs sendmail)
    "ruby": (["ruby", p("send.rb"), url], p("send.rb"), None) if shutil.which("ruby") else None,
    "lua": None, "luajit": None,
}
try:
    report("mail", [("200 messages", ["200"], "200"), ("2,000 messages", ["2000"], "2000")], compiled, interp, runs,
           "Node, Bun, PHP, Lua and LuaJIT have no SMTP client in their standard libraries.")
finally:
    sink.kill()
