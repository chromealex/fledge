#!/usr/bin/env python3
"""Benchmark of the websocket module: round trips to an echo server in the same program, small and large messages.
Rust: tungstenite with a thread per connection; Bun: Bun.serve and WebSocket. Usage: bench.py [runs]"""
import os, shutil, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from simple import FLEDGE, fledge_builds, report, sh  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
runs = int(sys.argv[1]) if len(sys.argv) > 1 else 5
tmp = tempfile.mkdtemp()
src = os.path.join(HERE, "echo.fdg")
sh(["cargo", "build", "--release", "-q"], cwd=os.path.join(HERE, "rust"))
fb = fledge_builds(src, tmp)
rust = os.path.join(HERE, "rust", "target", "release", "echo")
compiled = {
    "fledge --release": ([fb["fledge --release"]], src, fb["fledge --release"]),
    "fledge": ([fb["fledge"]], src, fb["fledge"]),
    "rust": ([rust], os.path.join(HERE, "rust", "src", "echo.rs"), rust),
}
bun = os.path.join(HERE, "echo.bun.js")
interp = {
    "fledge run": ([FLEDGE, "run", src], src, None),
    "fledge interp": None,
    "python": None, "node": None,  # no websocket server in their standard libraries (Node 22 has only a client)
    "bun": (["bun", bun], bun, None) if shutil.which("bun") else None,
    "php": None, "ruby": None, "lua": None, "luajit": None,
}
report("websocket", [("20,000 round trips of 100 B", ["20000", "100"], str(20000 * 100)),
                     ("2,000 round trips of 100 KB", ["2000", "100000"], str(2000 * 100000))], compiled, interp, runs,
       "Only Bun of the interpreters has a websocket server in its standard library; the interpreter of Fledge cannot "
       "give functions to C yet.")
