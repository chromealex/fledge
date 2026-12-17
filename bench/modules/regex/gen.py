#!/usr/bin/env python3
"""Writes log.txt, a web server log of about 100 MB (or SIZE MB), into DIR; the same bytes on every machine.
Usage: gen.py DIR [SIZE]"""
import os, sys
path = os.path.join(sys.argv[1], "log.txt")
size = int(sys.argv[2]) if len(sys.argv) > 2 else 100
users = ["alice", "bob", "carol", "dave", "erin", "frank", "grace", "heidi", "ivan", "judy", "mallory", "oscar"]
paths = ["/api/v1/users/%d", "/api/v1/orders/%d", "/static/app.%d.js", "/login", "/search?q=item%d", "/health"]
msgs = ["ok", "ok", "ok", "slow response", "upstream timeout after %d ms", "connection refused by 10.1.%d.4", "cache miss", "ok"]
levels = ["INFO", "INFO", "INFO", "INFO", "DEBUG", "WARN", "ERROR"]
x = 12345
def rnd(n):
    global x
    x = (x * 1103515245 + 12345) & 0x7fffffff
    return (x >> 8) % n
total, limit = [], 0, size * 1_000_000
with open(path, "w") as f:
    while total < limit:
        lines = []
        for _ in range(10000):
            lv = levels[rnd(len(levels))]
            st = [200, 200, 200, 201, 304, 404, 500, 503][rnd(8)]
            m = msgs[rnd(len(msgs))]
            if "%d" in m: m = m % rnd(1000)
            p = paths[rnd(len(paths))]
            if "%d" in p: p = p % rnd(10000)
            lines.append("2026-12-%02dT%02d:%02d:%02d.%03dZ %-5s [worker-%d] GET %s status=%d took=%dms user=%s ip=%d.%d.%d.%d mail=%s@example.com msg=\"%s\"\n" % (
                1 + rnd(28), rnd(24), rnd(60), rnd(60), rnd(1000), lv, rnd(32), p, st, rnd(2000),
                users[rnd(len(users))], 10 + rnd(200), rnd(256), rnd(256), rnd(256), users[rnd(len(users))], m))
        s = "".join(lines)
        f.write(s)
        total += len(s)
