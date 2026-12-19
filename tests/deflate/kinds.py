"""Files for tuning the compressor, by kind, made from this repository, its build outputs, the toolchains, system
headers, man pages and generators. Usage: python3 -I kinds.py REPO OUT. Writes OUT/tune/KIND.NAME and
OUT/check/KIND.NAME (for checking) and OUT/evil/KIND.NAME (made to be slow). None of the files is in the repository.
The check files are not fully unseen: misses on them (letters of DNA, a JSON of cargo, runs with gaps) showed which
kinds were missing for tuning; "added later" below is what came in for them."""
import glob, json, os, random, subprocess, sys, zlib
repo, out = sys.argv[1], sys.argv[2]
MAX = 8 << 20
for d in "tune", "check": os.makedirs(os.path.join(out, d), exist_ok=True)
def put(where, kind, name, data):
    data = data[:MAX]
    if data:
        with open(os.path.join(out, where, kind + "." + name), "wb") as f: f.write(data)
def read(p, n=MAX):
    try:
        with open(p, "rb") as f: return f.read(n)
    except OSError: return b""
def cat(paths):
    b = bytearray()
    for p in sorted(paths):
        if len(b) >= MAX: break
        if os.path.isfile(p): b += read(p)
    return bytes(b)
def run(*a): return subprocess.run(a, capture_output=True).stdout
G = lambda p: glob.glob(p, recursive=True)
R = lambda p: G(os.path.join(repo, p))
sdk = run("xcrun", "--show-sdk-path").decode().strip()
rust = run("rustc", "--print", "sysroot").decode().strip()
clang = run("xcrun", "-f", "clang").decode().strip()
src = [p for p in run("git", "-C", repo, "ls-files").decode().split("\n")]
def tracked(ext, pre=""): return [os.path.join(repo, p) for p in src if p.endswith(ext) and p.startswith(pre)]
# text
put("tune", "text", "docs", cat(tracked(".md")))
man = sorted(G("/usr/share/man/man[1357]/*"))
put("tune", "text", "man1", cat(p for p in man[::2]))
put("check", "text", "man2", cat(p for p in man[1::2]))
put("check", "text", "rustdoc", cat(G(rust + "/share/doc/**/*.md")))
# source code
put("tune", "code", "rust", cat(tracked(".rs", "src/")))
put("tune", "code", "fledge", cat(tracked(".fdg", "tests/")))
put("tune", "code", "runtime", cat(tracked(".c", "std/")))
h = sorted(G(sdk + "/usr/include/*.h"))
put("tune", "code", "headers1", cat(h[::2])); put("check", "code", "headers2", cat(h[1::2]))
put("check", "code", "bench", cat(tracked((".py", ".js", ".go", ".php", ".rb"), "bench/")))
for i, p in enumerate(sorted(tracked(".rs", "src/"), key=lambda p: -os.path.getsize(p))[:24:3]): put("check" if i % 2 else "tune", "code", "one%d.rs" % i, read(p))
# binaries
put("tune", "binary", "clang", read(clang)[0:MAX])
put("tune", "binary", "dylib", cat(G(rust + "/lib/rustlib/*/lib/libcore-*.rlib")))
put("check", "binary", "rustc", cat(G(rust + "/bin/*")))
put("check", "binary", "pe", cat(G("/opt/homebrew/Cellar/mingw-w64/*/toolchain-x86_64/x86_64-w64-mingw32/lib/*.dll")))
fl = os.path.realpath(os.path.join(repo, "target/release/fledge"))
put("tune", "binary", "fledge", read(fl)[4 << 20:12 << 20])
# logs, JSON: generators, two different shapes of each, and real git history and cargo metadata
def logs(r, n):
    path = ["/", "/api/items", "/search?q=tea", "/static/app.js", "/login", "/img/logo.png"]; ag = ["Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15", "curl/8.4.0", "Mozilla/5.0 (X11; Linux x86_64) Firefox/128.0", "Googlebot/2.1"]
    return "".join('10.0.%d.%d - - [18/Dec/2026:%02d:%02d:%02d +0000] "GET %s HTTP/1.1" %d %d "-" "%s"\n' % (r.randrange(256), r.randrange(256), i // 3600 % 24, i // 60 % 60, i % 60, r.choice(path), r.choice([200, 200, 200, 304, 404, 500]), r.randrange(99999), r.choice(ag)) for i in range(n)).encode()
def app(r, n):
    m = ["request done", "cache miss for key user:%d", "retry %d of 5", "connection closed by peer", "slow query took %d ms", "job queued"]
    b = []
    for i in range(n):
        t = r.choice(m); t = t % r.randrange(10000) if "%d" in t else t
        b.append("2026-12-18T%02d:%02d:%02d.%03dZ %-5s [worker-%d] trace=%016x %s\n" % (i // 36000 % 24, i // 600 % 60, i // 10 % 60, r.randrange(1000), r.choice(["INFO", "INFO", "WARN", "ERROR", "DEBUG"]), r.randrange(16), r.getrandbits(64), t))
    return "".join(b).encode()
def users(r, n): return json.dumps([{"id": i, "name": "user%d" % r.randrange(10**6), "score": r.random(), "tags": [r.choice(["red", "green", "blue"]), r.choice(["a", "bb", "ccc"])]} for i in range(n)]).encode()
def events(r, n): return "\n".join(json.dumps({"ts": 1766000000 + i, "event": r.choice(["view", "click", "buy"]), "user": {"id": "%032x" % r.getrandbits(128), "country": r.choice(["DE", "FR", "US", "JP"])}, "props": {"price": r.randrange(10000) / 100, "ok": r.random() < .5, "items": [r.randrange(100) for _ in range(r.randrange(6))]}}, separators=(",", ":")) for i in range(n)).encode()
put("tune", "log", "access", logs(random.Random(1), 60000)); put("check", "log", "access", logs(random.Random(2), 9000))
put("tune", "log", "app", app(random.Random(3), 50000)); put("check", "log", "git", run("git", "-C", repo, "log", "--stat", "-n", "1500", "--format=%H %ct%n%s"))
put("tune", "json", "users", users(random.Random(4), 60000)); put("check", "json", "users", users(random.Random(5), 5000))
put("tune", "json", "events", events(random.Random(6), 30000))
put("check", "json", "cargo", run("cargo", "metadata", "--offline", "--locked", "--format-version", "1", "--manifest-path", os.path.join(repo, "Cargo.toml")))
put("check", "json", "repo", cat(tracked(".json")))
# already compressed, random, tables of numbers
r = random.Random(7)
put("tune", "packed", "random", r.randbytes(1 << 20))
put("tune", "packed", "zlib", zlib.compress(cat(tracked(".rs", "src/")), 9))
put("check", "packed", "mixed", b"".join(r.randbytes(70000) + cat(tracked(".rs", "src/"))[i * 50000:(i + 1) * 50000] for i in range(12)))
put("tune", "numbers", "csv", "".join("%d,%.3f,%d\n" % (i, r.gauss(50, 9), r.randrange(1000)) for i in range(150000)).encode())
v = 0; b = bytearray()
for i in range(500000): v += r.randrange(-40, 41); b += (v & 0xffffffff).to_bytes(4, "little")
put("tune", "numbers", "walk32", bytes(b)); put("check", "numbers", "dna", bytes(r.choice(b"ACGT") for _ in range(2000000)))
# long runs
put("tune", "runs", "zeros", bytes(4 << 20)); put("tune", "runs", "period", b"abcdefghijklmnopq" * 200000)
put("tune", "runs", "mixed", b"".join(bytes([r.randrange(4)]) * r.randrange(1, 900) for _ in range(6000)))
put("check", "runs", "sparse", b"".join(bytes(r.randrange(3000)) + r.randbytes(r.randrange(1, 12)) for _ in range(1500)))
# tiny inputs
text, js = cat(tracked(".md")), events(random.Random(8), 2000)
for n in (1, 10, 50, 100, 300, 1000, 3000, 10000, 30000):
    put("tune", "tiny", "text%d" % n, text[9000:9000 + n]); put("tune", "tiny", "json%d" % n, js[:n])
    put("check", "tiny", "code%d" % n, cat(tracked(".rs", "src/"))[40000:40000 + n]); put("check", "tiny", "log%d" % n, logs(random.Random(n), 400)[:n])

# added later
r = random.Random(77); g = r.choices(b"ACGT", weights=[3, 2, 2, 3], k=900000)
for _ in range(60):
    a = r.randrange(800000); b = r.randrange(800000); n = r.randrange(50, 900); g[a:a + n] = g[b:b + n]
put("tune", "numbers", "genes", b"".join(bytes(g[i:i + 70]) + b"\n" for i in range(0, len(g), 70)))
put("tune", "numbers", "hex", r.randbytes(400000).hex().encode())
put("tune", "numbers", "digits", "".join(r.choice("0123456789") for _ in range(600000)).encode())
sdk = run("xcrun", "--show-sdk-path").decode().strip()
if sdk:
    src = os.path.join(out, "ast.c")
    with open(src, "w") as f: f.write("#include <stdio.h>\n#include <stdlib.h>\n")
    put("tune", "json", "ast", run("xcrun", "clang", "-fsyntax-only", "-Xclang", "-ast-dump=json", src)[:3 << 20])
    put("tune", "log", "listing", run("ls", "-lR", sdk + "/usr/include")[:2 << 20])
    put("tune", "code", "tbd", read(sdk + "/usr/lib/libSystem.B.tbd")[:1 << 20])
r = random.Random(4242)
put("tune", "runs", "holes", b"".join(bytes(r.randrange(2500)) + r.randbytes(r.randrange(1, 9)) for _ in range(1300)))
w = b"GET /index.html 200 10.0.0.1 error user session timeout request id=42 \n".split(b" ")
for s in range(12):
    n = r.randrange(60, 400); b = b""
    while len(b) < n: b += r.choice(w) + b" "
    put("tune", "tiny", "words%d" % s, b[:n])

# made to be slow for a search through hash chains

os.makedirs(os.path.join(out, "evil"), exist_ok=True); N = 4 << 20; r = random.Random(99)
def evil(n, b): put("evil", *n.split(".", 1), bytes(b[:N]))
def rep(f):
    b = bytearray()
    while len(b) < N: b += f()
    return b
# the same 4 bytes everywhere, then something else: every place of a chain fits 4 bytes and no more
evil("four.any", rep(lambda: b"abcd" + r.randbytes(3)))
evil("four.few", rep(lambda: b"abcd" + bytes([r.randrange(8), r.randrange(8)])))
evil("four.long", rep(lambda: b"abcd" + bytes(r.choices(b"xyz", k=5))))
# long common beginnings with a late difference: every comparison runs long
for L in (20, 60, 127, 129, 200, 257): evil("near.%d" % L, (lambda base: rep(lambda: base[:L] + r.randbytes(2)))(r.randbytes(300)))
# periods with small breaks
def broken(p, every):
    base = r.randbytes(p); b = bytearray(base * (N // p + 1))
    for i in range(0, N, every): b[i + r.randrange(every) if i + every < N else i] ^= 1 + r.randrange(255)
    return b
for p, e in ((2, 40), (3, 100), (4, 30), (5, 17), (7, 60), (16, 50), (64, 140), (100, 110), (255, 200), (1000, 130), (4096, 131), (32767, 100)): evil("period.%d_%d" % (p, e), broken(p, e))
# runs with breaks, few letters, words, de Bruijn like counters
evil("runs.31", rep(lambda: b"\0" * r.randrange(28, 34) + bytes([r.randrange(1, 4)])))
evil("runs.250", rep(lambda: b"\0" * r.randrange(240, 256) + bytes([r.randrange(1, 256)])))
evil("bits.two", bytes(r.choices(b"ab", k=N))); evil("bits.skew", bytes(r.choices(b"ab", weights=[19, 1], k=N))); evil("bits.four", bytes(r.choices(b"abcd", k=N)))
fib = [b"a", b"ab"]
while len(fib[-1]) < N: fib.append(fib[-1] + fib[-2])
evil("words.fibonacci", fib[-1]); w = [r.randbytes(5) for _ in range(40)]; evil("words.five", rep(lambda: r.choice(w))); w2 = [b"abcd" + r.randbytes(9) for _ in range(300)]; evil("words.prefix", rep(lambda: r.choice(w2)))
evil("count.be", b"".join(i.to_bytes(4, "big") for i in range(N // 4))); evil("count.text", b"".join(b"%08d" % i for i in range(N // 8)))
# fast data first, so that the depth is high, then slow data, again and again
evil("switch.a", rep(lambda: bytes(r.choices(b"the quick brown fox ", k=1)) * 3000 + b"".join(b"abcd" + r.randbytes(2) for _ in range(3000))))
