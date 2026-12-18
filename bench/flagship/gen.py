#!/usr/bin/env python3
"""Writes the input of the flagship program (logscope) into a folder, the same for every seed.

  python3 bench/flagship/gen.py DIR [--access N] [--app M] [--seed S]

DIR/access.jsonl  N lines of JSON, one request each (about 240 bytes a line); some lines are broken
DIR/app.csv       M lines of CSV: ts,host,service,level,message (messages with commas and quotes)
DIR/users.db      SQLite table users(id, plan, country, signup) for most users that appear in the logs
Defaults: N = 1,200,000 (about 290 MB), M = 1,000,000 (about 80 MB). Nothing of this goes into git.
"""
import argparse, json, os, random, sqlite3

ROUTES = [
    ("GET", "/api/v1/users/{id}", 30), ("GET", "/api/v1/users/{id}/orders", 12), ("POST", "/api/v1/orders", 8),
    ("GET", "/api/v1/orders/{id}", 10), ("GET", "/api/v1/products", 15), ("GET", "/api/v1/products/{id}", 20),
    ("PUT", "/api/v1/cart/{id}/items/{id}", 6), ("DELETE", "/api/v1/cart/{id}/items/{id}", 2), ("GET", "/health", 5),
    ("POST", "/api/v1/login", 4), ("GET", "/static/app.{id}.js", 9), ("GET", "/search", 11), ("POST", "/api/v2/events", 7),
    ("GET", "/api/v2/reports/{id}/export", 1), ("PATCH", "/api/v1/users/{id}", 2), ("GET", "/", 6),
]
STATUSES = [(200, 820), (201, 40), (204, 20), (301, 10), (304, 30), (400, 25), (401, 15), (403, 6), (404, 22),
            (429, 4), (500, 5), (502, 2), (503, 3), (504, 1)]
UAS = ["Mozilla/5.0 (Macintosh; Intel Mac OS X 14_2) AppleWebKit/605.1.15 Safari/605.1.15",
       "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/121.0 Safari/537.36",
       "Mozilla/5.0 (X11; Linux x86_64; rv:122.0) Gecko/20100101 Firefox/122.0",
       "okhttp/4.12.0", "python-requests/2.31", "curl/8.4.0",
       "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)",
       "Mozilla/5.0 (compatible; AhrefsBot/7.0)", "SemrushCrawler/1.0", "Mozilla/5.0 (iPhone; CPU iPhone OS 17_2) Mobile/15E148"]
UA_W = [30, 25, 12, 10, 5, 3, 3, 2, 1, 9]
SERVICES = ["api", "auth", "billing", "search", "worker"]
TARGETS = ["db-1.internal", "db-2.internal", "cache-1", "payments.example.com", "search-7", "s3.eu-west-1"]
PLANS = [("free", 60), ("pro", 25), ("team", 10), ("enterprise", 5)]
COUNTRIES = [("US", 30), ("DE", 12), ("GB", 9), ("FR", 8), ("IN", 8), ("BR", 7), ("JP", 6), ("CA", 5), ("NL", 4),
             ("PL", 4), ("SE", 3), ("ES", 2), ("KR", 2)]
DAY0 = 1773446400  # 2026-03-14T00:00:00Z
DAYS = 3


def pick(rng, items, weights):
    return rng.choices(items, weights=weights, k=1)[0]


def ts_text(t):
    import time
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(t))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dir")
    ap.add_argument("--access", type=int, default=1_200_000)
    ap.add_argument("--app", type=int, default=1_000_000)
    ap.add_argument("--users", type=int, default=25_000)
    ap.add_argument("--seed", type=int, default=7)
    a = ap.parse_args()
    rng = random.Random(a.seed)
    os.makedirs(a.dir, exist_ok=True)
    users = ["u%05d" % i for i in range(a.users)]
    # a few heavy users, many light ones
    uw = [1.0 / (1 + i) ** 0.8 for i in range(a.users)]
    rng.shuffle(uw)
    route_w = [r[2] for r in ROUTES]
    st_codes = [s[0] for s in STATUSES]
    st_w = [s[1] for s in STATUSES]
    span = DAYS * 86400
    # timestamps grow, with jitter, so the file looks like a real log
    with open(os.path.join(a.dir, "access.jsonl"), "w") as f:
        ucache = rng.choices(users, weights=uw, k=a.access)
        for i in range(a.access):
            t = DAY0 + i * span // a.access + rng.randint(0, 30)
            hour = (t // 3600) % 24
            m, r, _ = pick(rng, ROUTES, route_w)
            path = r
            while "{id}" in path:
                path = path.replace("{id}", str(rng.randint(1, 99999)), 1)
            if rng.random() < 0.15:
                path += "?page=%d&sort=%s" % (rng.randint(1, 40), rng.choice(["asc", "desc"]))
            st = pick(rng, st_codes, st_w)
            # slower and more errors in the evening peak
            base = 8.0 + (25.0 if 18 <= hour <= 21 else 0.0)
            lat = rng.lognormvariate(0, 0.9) * base
            if "export" in r:
                lat *= 40
            if st >= 500 and rng.random() < 0.5:
                lat += 1000 * rng.random()
            user = ucache[i] if rng.random() > 0.07 else "-"
            rec = {"ts": ts_text(t), "host": "web-%02d" % rng.randint(1, 12), "method": m, "path": path,
                   "status": st, "latency_ms": round(lat, 3), "bytes": rng.randint(0, 2_000_000 if "export" in r else 40_000),
                   "user": user, "ua": pick(rng, UAS, UA_W), "trace": "%016x" % rng.getrandbits(64)}
            line = json.dumps(rec, separators=(",", ":"))
            if rng.random() < 0.0007:
                line = line[: rng.randint(5, len(line) - 5)]  # a torn line, as after a crash
            f.write(line + "\n")
    with open(os.path.join(a.dir, "app.csv"), "w") as f:
        f.write("ts,host,service,level,message\n")
        for i in range(a.app):
            t = DAY0 + i * span // a.app + rng.randint(0, 30)
            svc = rng.choice(SERVICES)
            k = rng.random()
            if k < 0.55:
                lvl, msg = "INFO", "request handled in %dms" % rng.randint(1, 400)
            elif k < 0.70:
                lvl = rng.choice(["WARN", "ERROR"])
                msg = "timeout after %dms calling %s" % (rng.choice([1000, 2000, 5000, 30000]) + rng.randint(0, 99), rng.choice(TARGETS))
            elif k < 0.80:
                u = rng.choices(users[:4000], k=1)[0] if rng.random() < 0.8 else "u%05d" % rng.randint(0, 99)
                ip = "%d.%d.%d.%d" % (rng.randint(1, 223), rng.randint(0, 255), rng.randint(0, 255), rng.randint(1, 254))
                lvl, msg = "WARN", rng.choice(["login failed for user %s from %s", "Login FAILED for user %s from %s"]) % (u, ip)
            elif k < 0.90:
                kind = rng.choice(["SELECT", "SELECT", "SELECT", "UPDATE", "INSERT", "DELETE"])
                lvl, msg = "WARN", "slow query (%d ms): %s * FROM orders WHERE id = %d" % (int(rng.lognormvariate(5, 1)) + 100, kind, rng.randint(1, 10**6))
            elif k < 0.97:
                lvl, msg = "DEBUG", 'cache miss for key "k%d", fetching from %s' % (rng.randint(1, 10**5), rng.choice(TARGETS))
            else:
                lvl, msg = "ERROR", 'unexpected reply: {"code": %d, "detail": "bad gateway, retry"}' % rng.choice([500, 502, 503])
            msg = msg.replace('"', '""')
            if "," in msg or '"' in msg:
                msg = '"' + msg + '"'
            row = "%s,host-%d,%s,%s,%s" % (ts_text(t), rng.randint(1, 8), svc, lvl, msg)
            if rng.random() < 0.0005:
                row = "%s,host-%d,%s" % (ts_text(t), rng.randint(1, 8), svc)  # a cut row
            f.write(row + "\n")
    db = os.path.join(a.dir, "users.db")
    if os.path.exists(db):
        os.remove(db)
    con = sqlite3.connect(db)
    con.execute("create table users(id text primary key, plan text not null, country text not null, signup text not null)")
    rows = []
    for u in users:
        if rng.random() < 0.04:
            continue  # deleted accounts: in the logs, not in the table
        rows.append((u, pick(rng, [p[0] for p in PLANS], [p[1] for p in PLANS]),
                     pick(rng, [c[0] for c in COUNTRIES], [c[1] for c in COUNTRIES]),
                     ts_text(DAY0 - rng.randint(0, 900) * 86400)[:10]))
    con.executemany("insert into users values(?,?,?,?)", rows)
    con.commit()
    con.close()


if __name__ == "__main__":
    main()
