#!/usr/bin/env python3
"""Benchmark of the llm module against a local mock of the Anthropic Messages API (mock.mjs, Node), so that it
measures the overhead of the client only: N requests with their answers read (request body, HTTP, JSON), and one
stream of server-sent events with M text pieces. Rust: reqwest + serde_json; C: libcurl + json-c; Python:
http.client + json (standard library); Node and Bun: fetch; PHP: curl; Ruby: net/http. No real provider is called.
Usage: bench.py [runs]"""
import os, shutil, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from simple import FLEDGE, fledge_builds, free_port, report, sh  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
runs = int(sys.argv[1]) if len(sys.argv) > 1 else 5
CALLS, PIECES = 2000, 200_000
tmp = tempfile.mkdtemp()
h = lambda n: os.path.join(HERE, n)
src = h("client.fdg")
sh(["cargo", "build", "--release", "-q"], cwd=h("rust"))
fb = fledge_builds(src, tmp)
rust = h("rust/target/release/client")
compiled = {
    "fledge --release": ([fb["fledge --release"]], src, fb["fledge --release"]),
    "fledge": ([fb["fledge"]], src, fb["fledge"]),
    "rust": ([rust], h("rust/src/client.rs"), rust),
    "c": None,
}
inc = next((d for d in ("/opt/homebrew", "/usr/local", "/usr") if os.path.exists(f"{d}/include/json-c/json.h")), None)
if inc:
    c = os.path.join(tmp, "c_client")
    sh(["clang", "-O2", "-o", c, h("client.c"), f"-I{inc}/include", f"-L{inc}/lib", "-ljson-c", "-lcurl"])
    compiled["c"] = ([c], h("client.c"), c)
have = shutil.which
interp = {
    "fledge run": ([FLEDGE, "run", src], src, None),
    "fledge interp": ([FLEDGE, "run", "--interpret", src], src, None),
    "python": ([sys.executable, h("client.py")], h("client.py"), None),
    "node": (["node", h("client.mjs")], h("client.mjs"), None) if have("node") else None,
    "bun": (["bun", h("client.mjs")], h("client.mjs"), None) if have("bun") else None,
    "php": (["php", h("client.php")], h("client.php"), None) if have("php") else None,
    "ruby": (["ruby", h("client.rb")], h("client.rb"), None) if have("ruby") else None,
    "lua": None, "luajit": None,  # no HTTP client in Lua's standard library
}
port = free_port()
mock = subprocess.Popen(["node", h("mock.mjs"), str(port), str(PIECES)])
try:
    time.sleep(1)
    url = f"http://127.0.0.1:{port}"
    report("llm", [(f"{CALLS:,} requests", [url, "calls", str(CALLS)], str(CALLS * 595)),
                   (f"stream, {PIECES:,} pieces", [url, "stream"], str(PIECES * 13))], compiled, interp, runs,
           f"Client against a local Node mock of the Anthropic Messages API (bench/modules/llm/mock.mjs): {CALLS:,} "
           f"requests one after the other, each answer parsed; then one stream of {PIECES:,} text_delta events "
           f"({PIECES * 120 // 1_000_000} MB). Lua and LuaJIT have no HTTP client in their standard libraries.")
finally:
    mock.kill()
