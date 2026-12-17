"""Writes log.txt: about 32 MB of web server log lines, and log.txt.gz, the same as gzip level 6."""
import gzip, os, random, sys

random.seed(1)
paths = ["/", "/login", "/api/items", "/api/items/42", "/static/app.js", "/static/style.css", "/search?q=tea"]
agents = ["Mozilla/5.0 (Macintosh)", "curl/8.4.0", "Mozilla/5.0 (X11; Linux x86_64)", "Googlebot/2.1"]
lines = []
size = 0
i = 0
while size < 32 << 20:
    l = (f"10.0.{random.randrange(256)}.{random.randrange(256)} - - [18/Dec/2026:{i // 3600 % 24:02}:{i // 60 % 60:02}:{i % 60:02} +0000] "
         f"\"GET {random.choice(paths)} HTTP/1.1\" {random.choice([200, 200, 200, 304, 404, 500])} {random.randrange(100000)} "
         f"\"-\" \"{random.choice(agents)}\"\n")
    lines.append(l)
    size += len(l)
    i += 1
text = "".join(lines).encode()
d = sys.argv[1]
open(os.path.join(d, "log.txt"), "wb").write(text)
open(os.path.join(d, "log.txt.gz"), "wb").write(gzip.compress(text, 6, mtime=0))
