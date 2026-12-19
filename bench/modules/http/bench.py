#!/usr/bin/env python3
"""Benchmarks of the http module: servers under load (wrk) and client downloads.

Two kinds of tables (RULES.md): compiled (Fledge --release, Fledge, Rust with axum and ureq, C; C# with ASP.NET Core
Kestrel (JIT and NativeAOT), Java and Kotlin with the JDK's HttpServer and Jackson, Go net/http, Zig std.http, each
with its standard HTTP client; Swift only as a client (URLSession); see bench/langs.py)
and interpreters (fledge run, fledge run --interpret, Python, Node, Bun, PHP, Ruby, Lua, LuaJIT).
Usage: bench/modules/http/bench.py [runs] [--threads N] [--loaders N] [--seconds S]
The servers get few threads (default 1) and the load comes from several wrk processes (default 4, 2 threads each),
so that the generator is not what is measured. Server CPU time per request shows the cost of each server even
where the loopback of the kernel is the limit. TLS: the same, over HTTPS, with a self-signed certificate.
Needs wrk (brew install wrk / apt install wrk), cargo, clang, openssl; the interpreters that are installed.
Prints the markdown of bench/modules/README.md, section http.
"""
import json, os, re, shutil, socket, subprocess, sys, tempfile, time, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
sys.path.insert(0, os.path.join(ROOT, "bench"))
import marks  # noqa: E402
import native  # noqa: E402
