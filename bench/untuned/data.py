"""Makes the generated texts and binary files of this folder: data.py DIR. The same bytes on every machine: random numbers
come from getrandbits with a fixed seed, the texts of this repository from a fixed commit (they need its history)."""
import base64, os, random, struct, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
COMMIT = "80dd7e70"
R = random.Random()


def below(n):
    return R.getrandbits(40) % n


def pick(a):
    return a[below(len(a))]


WORDS = ("time year people way day man thing woman life child world school state family student group country problem hand part "
         "place case week company system program question work number night point home water room mother area money story fact "
         "month lot right study book eye job word business issue side kind head house service friend father power hour game line "
         "end member law car city community name president team minute idea body information back parent face others level office "
         "door health person art war history party result change morning reason research girl guy moment air teacher force").split()
OTHER = "Übergröße naïve Ελλάδα Москва 東京 서울 مرحبا שלום ñandú 😀 🚀 café".split()


def words(n):
    return " ".join(pick(WORDS) for _ in range(n))


def repo(*paths):
    """the files of this repository under paths, one after another"""
    # bench/reproduce.sh runs a copy of bench/ outside the repository and says where that is
    top = os.environ.get("BENCH_REPO") or subprocess.run(["git", "-C", HERE, "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True).stdout.strip()
    names = subprocess.run(["git", "-C", top, "ls-tree", "-r", "--name-only", COMMIT, *paths], capture_output=True, text=True, check=True).stdout.split("\n")
    return b"".join(subprocess.run(["git", "-C", top, "show", f"{COMMIT}:{n}"], capture_output=True, check=True).stdout
                    for n in names if n.endswith((".c", ".rs", ".fdg", ".md")))


# ---- gzip
def gz():
    yield "source", repo("src", "std")
    yield "docs", repo("spec", "bench/modules", "SPEC.md", "README.md")
    yield "records", b"".join(struct.pack("<IHhfd", i, below(50), below(2000) - 1000, below(10000) / 16, below(1 << 30) / 1024) for i in range(200000))
    yield "dna", bytes(b"ACGT"[b & 3] for b in R.getrandbits(8 * 4000000).to_bytes(4000000, "little"))
    yield "base64", base64.encodebytes(R.getrandbits(8 * 3000000).to_bytes(3000000, "little"))
    yield "random", R.getrandbits(8 * 4000000).to_bytes(4000000, "little")
    yield "zeros", bytes(4000000)


# ---- JSON
def j(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def coordinates(n):
    """like a map: long lists of pairs of numbers"""
    f = ",".join('{"type":"Feature","geometry":{"type":"Polygon","coordinates":[[' + ",".join(
        f"[{below(360000000) - 180000000}e-6,{below(90)}.{below(10**14):014d}]" for _ in range(5 + below(60))) + ']]},"properties":null}' for _ in range(n))
    return '{"type":"FeatureCollection","features":[' + f + "]}"


def messages(n):
    """long strings, with escapes and letters outside ASCII"""
    def text():
        t = j(" ".join(pick(OTHER) if below(8) == 0 else pick(WORDS) for _ in range(5 + below(80))) + pick(["", '\n"quoted"', "\\"]))
        return t[:-1] + pick(["", "\\u00e9\\u20ac", "\\ud83d\\ude00", "\\/"]) + '"'
    return "[" + ",\n ".join(f'{{"from": {text()}, "text": {text()}, "read": {pick(["true", "false", "null"])}}}' for _ in range(n)) + "]"


def deep(n):
    """many small objects and arrays inside each other, pretty-printed, every key different"""
    def node(d, pad):
        if d == 0:
            return pick(["1", "-0.5", "true", "null", '""', "[]", "{}"])
        inner = pad + "    "
        if below(2):
            return "[\n" + ",\n".join(inner + node(d - 1, inner) for _ in range(1 + below(3))) + f"\n{pad}]"
        return "{\n" + ",\n".join(f'{inner}"k{i}_{below(10**6)}": {node(d - 1, inner)}' for i in range(1 + below(3))) + f"\n{pad}}}"
    return "[" + ",\n".join(node(9, "") for _ in range(n)) + "]"


def json():
    yield "coordinates", coordinates(4000).encode(), coordinates(1).encode()
    yield "messages", messages(8000).encode(), messages(2).encode()
    yield "nested", deep(120).encode(), deep(1).encode()


# ---- CSV
def csv():
    def quoted(n):  # every field in quotes, with commas, quotes and line breaks in them
        return "".join(",".join('"' + words(1 + below(12)) + pick(["", ", ", '""', "\n", " €"]) + '"' for _ in range(6)) + "\n" for _ in range(n))

    def wide(n):  # 300 short columns, many of them empty
        return "".join(",".join("" if below(3) == 0 else str(below(100)) for _ in range(299)) + ",x\r\n" for _ in range(n))

    def measured(n):  # long numbers
        return "".join(f"{i},{below(10**9)}.{below(10**6):06d},-{below(90)}.{below(10**12):012d},{below(10**15)}\n" for i in range(n))
    yield "quoted", quoted(20000).encode(), quoted(5).encode()
    yield "wide", wide(10000).encode(), wide(2).encode()
    yield "numbers", measured(200000).encode(), measured(30).encode()


# ---- regex: texts for the programs of bench/modules/regex, which read log.txt
def regex():
    def prose(n):  # hardly any match
        return "".join(words(8 + below(12)).capitalize() + pick([". ", ".\n", ", said ana@example.com 10.0.0.1 status=500 took=3ms timeout. " if below(400) == 0 else "; "]) for _ in range(n)) \
            + "\nana@example.com 10.0.0.1 status=500 took=3ms timeout\n"

    def dense(n):  # nothing but matches
        return "".join(f"{below(256)}.{below(256)}.{below(256)}.{below(256)} u{below(999)}@example.com status=5{below(10)}{below(10)} took={below(9999)}ms {pick(['TIMEOUT', 'Refused', 'refused'])}\n" for _ in range(n))

    def near(n):  # almost a match, again and again
        return "".join(pick([f"{below(999)}.{below(999)}.{below(999)}.x ", f"{below(99999)}.{below(9999)}.1.2 ", "someone_with_a_long_name@example.org ", "status=404 took=12ms ", "status=5xx ", "timeou refuse time out ", "TIMEOU "]) for _ in range(n)) \
            + "\nana@example.com 10.0.0.1 status=500 took=3ms timeout\n"

    def oneline(n):  # other alphabets, no line break
        return "".join(pick(OTHER) + " " + (pick(WORDS) if below(50) else f"{below(256)}.{below(256)}.{below(256)}.{below(256)} m@example.com status=503 took=7ms timeout") + " " for _ in range(n))
    yield "prose", prose(300000).encode(), prose(40).encode()
    yield "dense", dense(250000).encode(), dense(40).encode()
    yield "near-misses", near(900000).encode(), near(100).encode()
    yield "alphabets", oneline(900000).encode(), oneline(200).encode()


def save(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


if __name__ == "__main__":
    out = sys.argv[1]
    R.seed(1)
    for name, data in gz():
        save(f"{out}/gz/{name}-large", data)
        save(f"{out}/gz/{name}-small", data[len(data) // 2:][:2000])
    for make, ext in ((json, "json"), (csv, "csv")):
        R.seed(2)
        for name, large, small in make():
            save(f"{out}/{ext}/{name}-large.{ext}", large)
            save(f"{out}/{ext}/{name}-small.{ext}", small)
    R.seed(3)
    for name, large, small in regex():
        save(f"{out}/regex/{name}-large/log.txt", large)
        save(f"{out}/regex/{name}-small/log.txt", small)
