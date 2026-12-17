#!/usr/bin/env python3
"""Benchmark of the jobs module: N tasks due after 0 to 99 ms, run on a scheduler, then wait for all.
Rust: tokio timers on one thread; Python: asyncio call_later; Node and Bun: setTimeout. Usage: bench.py [runs]"""
import os, shutil, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from simple import FLEDGE, fledge_builds, report, sh  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
runs = int(sys.argv[1]) if len(sys.argv) > 1 else 5
tmp = tempfile.mkdtemp()
src = os.path.join(HERE, "timers.fdg")
sh(["cargo", "build", "--release", "-q"], cwd=os.path.join(HERE, "rust"))
fb = fledge_builds(src, tmp)
rust = os.path.join(HERE, "rust", "target", "release", "timers")
compiled = {
    "fledge --release": ([fb["fledge --release"]], src, fb["fledge --release"]),
    "fledge": ([fb["fledge"]], src, fb["fledge"]),
    "rust": ([rust], os.path.join(HERE, "rust", "src", "timers.rs"), rust),
}
js = os.path.join(HERE, "timers.js")
interp = {
    "fledge run": ([FLEDGE, "run", src], src, None),
    "fledge interp": None,  # the interpreter cannot give a Fledge function to C (jobs.after)
    "python": ([sys.executable, os.path.join(HERE, "timers.py")], os.path.join(HERE, "timers.py"), None),
    "node": (["node", js], js, None) if shutil.which("node") else None,
    "bun": (["bun", js], js, None) if shutil.which("bun") else None,
    "php": None, "ruby": None, "lua": None, "luajit": None,  # no timers in their standard libraries
}
report("jobs", [("100,000 tasks", ["100000"], "100000"), ("1,000,000 tasks", ["1000000"], "1000000")], compiled, interp, runs,
       "PHP, Ruby, Lua and LuaJIT have no timer scheduler in their standard libraries; the interpreter of Fledge "
       "cannot give functions to C yet. The floor is 0.1 s, when the last tasks are due.")
