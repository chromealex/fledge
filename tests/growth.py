#!/usr/bin/env python3
"""Memory that a loop keeps for each of its rounds: for every way to make a value, every place to store it and every
function of std, a loop of N rounds and one of 4N rounds must have the same peak memory, which the program itself reads.

What still grows stands in tests/growth_known.txt with the bytes kept per round. A case that grows and isn't there
fails, one that keeps clearly more than written there fails, and so does one that has become flat (take it out with
--update). The cases of std come from the modules themselves: a new function gets its arguments by their types; one
that needs others must be added to ARGS below, or to SKIP with the reason.

Usage: python3 tests/growth.py FLEDGE [--update] [--mode release,run,interpret] [part of a name]"""
import os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
KNOWN = os.path.join(HERE, "growth_known.txt")
MODES = ["release", "run", "interpret"]
ROUNDS = 40000  # and four times as many; enough to fill more than one chunk of 1 MB with 16 bytes each
LIMIT = 16  # bytes per round that still count as flat; see limit and verdict
NOISE = 200000  # bytes by which two peaks may differ

# type: its text, an empty value, its size, and expressions that make one (i is the round)
TYPES = {
    "ints": ("[int]", "[]", "len(X)", {
        "array": "array(10, i)", "literal": "[i, i+1, i+2, 4, 5, 6, 7, 8]", "copy": "copy(d.base)", "slice": "d.base[1..]",
        "map": "map(d.base, x => x+i)", "filter": "filter(d.base, x => x != i)", "range": "range(0, 10)",
        "unique": "unique(d.base)", "function": "mk_ints(i)", "json": 'json.read([int], "[1,2,3]")??[]'}),
    "str": ("str", '""', "len(X)", {
        "str": '"value number "+str(i)', "interpolation": '$"value number {i} of many"', "upper": "upper(d.text)",
        "replace": 'replace(d.text, "a", "bb")', "slice": "d.text[1..]", "join": 'join(d.words, ",")', "function": "mk_str(i)"}),
    "strs": ("[str]", "[]", "len(X)", {
        "literal": '["a"+str(i), "b"]', "array": 'array(4, "x"+str(i))', "split": 'split(d.text, "a")',
        "map": "map(d.base, x => str(x+i))", "filter": "filter(d.words, x => len(x) != i)", "copy": "copy(d.words)",
        "keys": "keys(d.dict)", "function": "mk_strs(i)"}),
    "dict": ("{str: int}", "{}", "len(X)", {"literal": '{"a": i, "b": 2}', "copy": "copy(d.dict)", "function": "mk_dict(i)"}),
    "struct": ("P", "P { n: 0, xs: [] }", "len(X.xs)", {
        "literal": "P { n: i, xs: [i, 2, 3, 4] }", "array inside": "P { n: i, xs: array(10, 0) }",
        "slice inside": "P { n: i, xs: d.base[1..] }", "map inside": "P { n: i, xs: map(d.base, x => x+i) }", "function": "mk_struct(i)"}),
    "grid": ("[[int]]", "[]", "len(X)", {
        "literal": "[[i, 1], [i, 2]]", "arrays": "[array(10, 0), array(10, 1)]", "map": "map([1, 2, 3], x => array(4, x))", "copy": "copy(d.grid)"}),
    "enum": ("E", "E.No", "size(X)", {"literal": "E.Two([i, 2, 3])", "array inside": "E.Two(array(10, 0))", "function": "mk_enum(i)"}),
}
# place: what stands before the loop, the store, what is read at the end. KIND is the name of the type, V the value.
PLACES = {
    "nowhere": ("var t = 0", "let z: TYPE = V\n\t\tt += SIZE(z)", None),
    "element": ("let a = map(range(0, 50), x => none_KIND())", "a[i%50] = V", "a[1]"),
    "map value": ("let m: {int: TYPE} = {}\n\tm[1] = none_KIND()", "m[i%50] = V", "m[1]"),
    "field": ("let w = W_KIND { v: none_KIND() }", "w.v = V", "w.v"),
    "field of element": ("let a = map(range(0, 50), x => W_KIND { v: none_KIND() })", "a[i%50].v = V", "a[1].v"),
    "inner array": ("let a = map(range(0, 9), x => map(range(0, 9), y => none_KIND()))", "a[i%9][1] = V", "a[1][1]"),
    "local": ("var v: TYPE = none_KIND()", "v = V", "v"),
    "global": ("", "g_KIND = V", "g_KIND"),
    "field by a function": ("let w = W_KIND { v: none_KIND() }", "put_KIND(w, V)", "w.v"),
    # a map that a function gets, and a map in a field of a struct that it gets (a cache): what the store replaces.
    # The cache keeps what is not a text in every mode, and texts under --interpret: planned for 1.1 (spec/memory.md)
    "map value by a function": ("let m: {str: TYPE} = {}\n\tm[\"k 1\"] = none_KIND()", "putm_KIND(m, \"k \"+str(i%50), V)", "m[\"k 1\"]"),
    "map of a field by a function": ("let c = C_KIND { m: {}, n: 0 }\n\tc.m[1] = none_KIND()", "putc_KIND(c, V)", "c.m[1]"),
    "queue": ("let q: [TYPE] = []", "push(q, V)\n\t\tif len(q) > 50 { remove(q, 0) }", "q[0]"),
    "stack": ("let q: [TYPE] = []", "push(q, V)\n\t\tif len(q) > 50 { pop(q) }", "q[0]"),
}
# loops of their own: the body of a round, which adds to t
BODIES = {
    "a function links new nodes into a pile of the round": "let pile = LinkPile { top: none }\n\t\tfor k in 0..13 { link_push(pile, LinkNode { size: k+i, next: none }) }\n\t\tt += link_top(pile)-i",
    "a function: fresh rows replace a field with a computed value": "d.grid = array(2, [i+1])\n\t\td.grid[0][0] += 1\n\t\tt += d.grid[0][0]-d.grid[1][0]",
    "a function: fresh rows replace a field with an inner array": "d.grid = array(2, array(1, i+1))\n\t\td.grid[0][0] += 1\n\t\tt += d.grid[0][0]-d.grid[1][0]",
    "a function: fresh rows replace a field": "d.grid = array(2, [i])\n\t\td.grid[0][0] += 1\n\t\tt += d.grid[0][0]-d.grid[1][0]",
    "a function: fresh rows replace a field with literals": "d.grid = [[i], [i]]\n\t\td.grid[0][0] += 1\n\t\tt += d.grid[0][0]-d.grid[1][0]",
    "a function pushes to a local array": "let r: [str] = []\n\t\tfill(r, i)\n\t\tt += len(r)",
    "a function sets a field of a local struct": "let w = W_str { v: \"\" }\n\t\tput_str(w, \"e\"+str(i))\n\t\tt += len(w.v)",
    "a function pushes to a field of a local struct": "let p = P { n: 0, xs: [] }\n\t\tadd(p, i)\n\t\tt += len(p.xs)",
    "a function fills a local map": "let m: {str: int} = {}\n\t\tcount(m, str(i))\n\t\tt += len(m)",
}

# std: values for parameters by type ("module.Type" for types of a module), arguments of single functions, and what
# can't be called in a loop here
VALUES = {
    "str": '"a=1"', "int": "2", "long": "2", "u64": "u64(2)", "f64": "0.5", "float": "0.5", "f32": "f32(0.5)", "bool": "true",
    "i128": "i128(2)", "u128": "u128(2)", "[str]": '["a", "b"]', "[int]": "[3, 1, 2]", "[[str]]": '[["a", "b"], ["c"]]', "[u8]": "array(64, 0)", "[long]": "[long(3), long(1)]",
    "{str: str}": '{"a": "1", "b": "2"}', "vec3": "vec3(0.0, 1.0, 0.5)", "vec4": "vec4(0.0, 0.0, 0.0, 1.0)", "mat4": "vector.identity()",
    "fixed.Q16": "fixed.q16(2)", "fixed.Q32": "fixed.ratio32(1, 3)", "json.Value": 'json.parse("[1,{\\"a\\":[true,null]}]")?', "json.Reader": 'json.reader("[1, 2]")', "json.ptr": "json.writer()",
    "random.Pcg": "random.pcg(1, 2)", "random.Alias": "random.alias([long(3), long(1)])",
    "csv.Reader": 'csv.reader("a,b\\n1,2\\n")',
    "regex.Scan": 'regex.scan("a+", "baab")', "unicode.Scan": 'unicode.scan("aé")',
    "url.Url": 'url.parse("https://a.b/c?d=e#f")?', "image.Image": "image.new(8, 8, 0)",
    "inflate.Stream": "inflate.open(inflate.Format.Gzip, 1000)?", "inflate.Format": "inflate.Format.Gzip",
    "cli.Options": 'cli.options("p", "about")', "log.Level": "log.Level.Debug", "reflect.Reader": "reflect.reader(array(64, 0))",
    "collections.Set[T]": 'collections.set_of(["a", "b"])', "collections.Deque[T]": 'collections.deque_of(["a", "b"])',
    "collections.Heap[T]": 'collections.heap_of(["a", "b"])', "collections.Counter[T]": 'collections.counter_of(["a", "b"])',
    "collections.SortedMap[K, V]": "sorted()", "collections.LRU[K, V]": "recent()", "T": '"a"', "K": '"a"', "V": "2",
    "sqlite.Db": "d.db", "sqlite.Value": "sqlite.Value.Int(1)", "sqlite.[Value]": "[]", "sqlite.str": '"select a from t"',
    "zip.[File]": '[zip.File { name: "a", data: "b" }]',
    "encoding.str": '"aGVsbG8gd29ybGQh"', "cli.[str]": "[]", "fn(T) -> K": "x => x",
    "[T]": '["a", "b"]', "[A]": '["a", "b"]', "[B]": "[1, 2]",
}
# whole calls, where arguments by type don't do
CALLS = {
    "unicode.count": 'unicode.count("aé1", unicode.is_letter)',
    **{f"collections.{f}": f"collections.{f}[str]()" for f in ["set", "deque", "heap", "max_heap", "counter"]},
    "collections.sorted_map": "collections.sorted_map[str, int]()", "collections.lru": "collections.lru[str, int](4)",
    "json.parse": 'json.parse("[1,{\\"a\\":[true,null]}]")', "collections.deque_get": 'collections.deque_get(collections.deque_of(["a", "b"]), 1)',
    "json.at": "json.at(d.value, 0)", "regex.group": 'regex.group(d.found, "n")', "time.parse": 'time.parse("2024-01-02", "%Y-%m-%d")',
    "encoding.from_hex": 'encoding.from_hex("6869")', "html.render": 'html.render("<b>{{a}}</b>{{#b}}z{{/b}}", {"a": "1", "b": "2"})',
    "url.parse": 'url.parse("https://a.b/c?d=e#f")', "url.resolve": 'url.resolve("https://a.b/c", "../d")',
    "crypto.verify_password": 'crypto.verify_password(d.hash, "a=1")', "crypto.sign": 'crypto.sign(d.keys.secret, "a=1")',
    "crypto.verify": "crypto.verify(d.keys.public, d.signed, d.signed)", "crypto.encrypt": 'crypto.encrypt(d.key, "a=1")',
    "crypto.decrypt": "crypto.decrypt(d.key, d.box)", "config.parse_toml": 'config.parse_toml("a = 1\\n[b]\\nc = \\"x\\"\\n")',
    "zip.decompress": "zip.decompress(d.gz)", "zip.decompress_max": "zip.decompress_max(d.gz, 1000)", "inflate.all": "inflate.all(d.gz, inflate.Format.Auto, 1000)",
    "image.decode": "image.decode(d.png)", "image.encode": 'image.encode(d.img, "png", 1)', "fs.list": 'fs.list(".")', "fs.walk": 'fs.walk(".")', "fs.walk_info": 'fs.walk_info(".")',
    "process.run": 'process.run("true", [])', "process.pipe": 'process.pipe("cat", [], "a")', "process.shell": 'process.shell("true")',
    "process.cd": 'process.cd(".")', "process.set_env": 'process.set_env("GROWTH", "1")', "process.env": 'process.env("PATH")',
}
# whole rounds, for what must be closed again or needs a step before
ROUND = {
    **{f"fs.{name}": 'let lines = fs.lines("lines.txt")?\n\t\t' + action + 'fs.stop(lines)' for name, action in {
        "lines": "", "next": "let row = fs.next(lines)\n\t\t", "err": "let message = fs.err(lines)\n\t\t", "stop": "", "ended": "fs.ended(lines)?\n\t\t"}.items()},
    "csv.open": 'fs.write("a.csv", "a,b\\n1,2\\n")?\n\t\tlet r = csv.open("a.csv")?\n\t\tfor k in 0..3 { csv.next(r) }',
    "fs.info": 'fs.write("a", "b")?\n\t\tlet z = fs.info("a")?', "fs.remove": 'fs.write("a", "b")?\n\t\tfs.remove("a")?',
    "fs.copy": 'fs.write("a", "b")?\n\t\tfs.copy("a", "c")?', "fs.read": 'fs.write("a", "b")?\n\t\tfs.read("a", 0, 1)?', "fs.rename": 'fs.write("a", "b")?\n\t\tfs.rename("a", "c")?',
    "fs.files": 'for f in fs.files(".")? { }', "fs.files_next": 'let w = fs.files(".")?\n\t\tlet f = fs.files_next(w)\n\t\tfs.files_stop(w)',
    "fs.files_err": 'let w = fs.files(".")?\n\t\tlet m = fs.files_err(w)\n\t\tfs.files_stop(w)', "fs.files_stop": 'let w = fs.files(".")?\n\t\tfs.files_stop(w)',
    "fs.files_ended": 'let w = fs.files(".")?\n\t\tfs.files_ended(w)?\n\t\tfs.files_stop(w)',
    "fs.temp_file": "let z = fs.temp_file()?\n\t\tfs.remove(z)?", "fs.temp_dir": "let z = fs.temp_dir()?\n\t\tfs.remove(z)?",
    "inflate.open": "let z = inflate.open(inflate.Format.Auto, 1000)?\n\t\tinflate.close(z)",
    "inflate.close": "let z = inflate.open(inflate.Format.Auto, 1000)?\n\t\tinflate.close(z)",
    "inflate.feed": "let z = inflate.open(inflate.Format.Auto, 1000)?\n\t\tinflate.feed(z, d.gz, true)\n\t\tinflate.close(z)",
    "inflate.next": "let z = inflate.open(inflate.Format.Auto, 1000)?\n\t\tinflate.feed(z, d.gz, true)\n\t\tlet r = inflate.next(z)?\n\t\tinflate.close(z)",
    "image.write": 'image.write("a.png", d.img)?', "image.read": 'image.write("a.png", d.img)?\n\t\tlet z = image.read("a.png")?',
    **{f"zip.{f}": f'zip.write("a.zip", [zip.File {{ name: "a", data: "b" }}])?\n\t\tlet z = zip.{f}({a})?' for f, a in {
        "list": '"a.zip"', "read": '"a.zip", "a"', "read_max": '"a.zip", "a", 1000', "read_all": '"a.zip"', "read_all_max": '"a.zip", 1000',
        "extract": '"a.zip", "out"', "extract_max": '"a.zip", "out", 1000'}.items()},
    "sqlite.open": 'let z = sqlite.open(":memory:")?\n\t\tsqlite.close(z)',
    "sqlite.close": 'let z = sqlite.open(":memory:")?\n\t\tsqlite.close(z)',
    "sqlite.query": 'let z = sqlite.query(d.db, "select a from t", [])?\n\t\tsqlite.stop(z)',
    "sqlite.next": 'let z = sqlite.query(d.db, "select a from t", [])?\n\t\tlet r = sqlite.next(z)\n\t\tsqlite.stop(z)',
    "sqlite.err": 'let z = sqlite.query(d.db, "select a from t", [])?\n\t\tlet message = sqlite.err(z)\n\t\tsqlite.stop(z)',
    "sqlite.stop": 'let z = sqlite.query(d.db, "select a from t", [])?\n\t\tsqlite.stop(z)',
    "sqlite.ended": 'let z = sqlite.query(d.db, "select a from t", [])?\n\t\tsqlite.ended(z)?\n\t\tsqlite.stop(z)',
    "sqlite.commit": "sqlite.begin(d.db)?\n\t\tsqlite.commit(d.db)?",
    "sqlite.begin": "sqlite.begin(d.db)?\n\t\tsqlite.rollback(d.db)?",
    "sqlite.rollback": "sqlite.begin(d.db)?\n\t\tsqlite.rollback(d.db)?",
}
SKIP = {
    "audio": "needs a sound device", "c": "for code with pointers", "com": "Windows only", "gl": "needs a GPU", "js": "browser only",
    "llm": "asks a server", "mail": "needs a server", "objc": "macOS only", "postgres": "needs a server", "vk": "needs a GPU",
    "simd": "values of numbers: nothing to keep", "webgl": "browser only", "webgpu": "browser only", "websocket": "needs a server", "window": "opens a window",
    **{f"sqlite.{f}": "only for the module, without the lock it crashes" for f in ["enter", "leave", "leave_after", "stop_now"]},
    "cli.parse": "reads the arguments of the program",
    "json.numeric_rows": "called by generated readers only",
    "http": "needs a server", "jobs": "runs in the background", "prop": "only in tests",
}
# fields of Data, which each case gets, and their values
DATA = {"json": ("value: json.Value", 'value: json.parse("[1,{\\"a\\":[true,null]}]")??json.Null'),
    "regex": ("found: regex.Match", 'found: regex.find_all("(?<n>a+)", "baab")[0]'),
    "crypto": ("hash: str\n\tkeys: crypto.KeyPair\n\tkey: str\n\tbox: str\n\tsigned: str", "hash: hash, keys: keys, key: key, box: box, signed: signed"),
    "zip": ("gz: str", 'gz: zip.compress("hello")?'), "inflate": ("gz: str", 'gz: zip.compress("hello")?'),
    "image": ("img: image.Image\n\tpng: [u8]", 'img: image.new(8, 8, 0), png: image.encode(image.new(8, 8, 0), "png", 1)?'),
    "sqlite": ("db: sqlite.Db", "db: memory()?"),
}
SETUP = {"fs": 'fs.write("lines.txt", "one\\ntwo\\n")?\n\t',
         "crypto": 'let hash = crypto.hash_password("a=1")?\n\tlet keys = crypto.sign_keys()\n\tlet key = crypto.key()\n\tlet box = crypto.encrypt(key, "a")?\n\tlet signed = crypto.sign(keys.secret, "a")?\n\t'}
# functions for the cases of a module
HELP = {
    "sqlite": """
fn memory() -> sqlite.Db! {
	let db = sqlite.open(":memory:")?
	sqlite.run(db, "create table t (a)", [])?
	sqlite.run(db, "insert into t values (1), ('x')", [])?
	return db
}
""",
    "collections": """
fn sorted() -> collections.SortedMap[str, int] {
	let m: collections.SortedMap[str, int] = collections.sorted_map()
	collections.sorted_map_set(m, "a", 1)
	return m
}

fn recent() -> collections.LRU[str, int] {
	let l: collections.LRU[str, int] = collections.lru(4)
	collections.lru_put(l, "a", 1)
	return l
}
""",
}
# bytes by which the peak varies from run to run: hashes of passwords work in 64 MB, and some modules take memory from the
# system, which keeps more or less of it when the machine is busy
ROOM = {"crypto.hash_password": 8 << 20, "crypto.verify_password": 8 << 20, "zip": 1 << 20, "image": 1 << 20, "sqlite": 1 << 20, "inflate": 1 << 20, "fs.walk": 1 << 20, "fs.walk_info": 1 << 20, "fs.files": 1 << 20}
# Fewer rounds for slow calls. csv.open, fs.list, the calls on open files and folders, and the processes need more
# rounds to get past allocator warmup: their peak settles below 5 MB after 5000 to 40000 rounds, processes after 1000 to 4000.
FEW = {"crypto": 2000, "crypto.hash_password": 12, "crypto.verify_password": 12, "process": 100, "process.run": 4000, "process.pipe": 4000, "process.shell": 4000, "zip.compress": 3000, "image": 600, "zip": 400, "fs": 1000, "csv.open": 16000, "fs.list": 16000, "fs.next": 40000, "fs.files_next": 40000, "fs.files_err": 40000, "fs.files_ended": 40000, "fs.files_stop": 40000, "sqlite.open": 1000, "sqlite.close": 1000,
       "log": 4000, "inflate": 4000}

HEAD = """
struct P {
	n: int
	xs: [int]
}

enum E {
	No
	Two([int])
}

struct Data {
	base: [int]
	text: str
	words: [str]
	dict: {str: int}
	grid: [[int]]
}

fn size(e: E) -> int {
	return match e {
		No => 0
		Two(x) => len(x)
	}
}

fn mk_ints(i: int) -> [int] {
	let r: [int] = []
	for k in 0..10 { push(r, k+i) }
	return r
}

fn mk_str(i: int) -> str { return "text "+str(i) }

fn mk_strs(i: int) -> [str] { return ["w"+str(i), "v"] }

fn mk_dict(i: int) -> {str: int} { return {"a": i, "b": 1} }

fn mk_struct(i: int) -> P { return P { n: i, xs: [i, 2, 3] } }

fn mk_enum(i: int) -> E { return E.Two([i, 2, 3]) }

fn fill(xs: [str], i: int) { push(xs, "e"+str(i)) }

fn add(p: P, i: int) { push(p.xs, i) }

fn count(m: {str: int}, k: str) { m[k] = 1 }
"""


def signatures(module):
    """(name, parameter types, result) of each public function of a standard module"""
    for m in re.finditer(r"^fn ([a-z]\w*)(?:\[[^\]]*\])?\((.*)\{$|^fn ([a-z]\w*)(?:\[[^\]]*\])?\((.*?)\{ .*\}$", open(f"{HERE}/../std/{module}.fdg", encoding="utf-8").read(), re.M):
        types, depth, part, untyped = [], 0, "", 0
        text = m[2] or m[4]
        for at, c in enumerate(text):
            end = c == ")" and not depth
            if end or c == "," and not depth:
                # `a, b: f64`: the names before a type take it too
                if ":" not in part:
                    untyped += bool(part.strip())
                elif part.strip():
                    types += [part.split(":", 1)[1].strip()] * (untyped + 1)
                    untyped = 0
                part = ""
                if end:
                    break
            else:
                part += c
                depth += (c in "([{") - (c in ")]}")
        yield m[1] or m[3], types, text[at + 1:].strip().removeprefix("->").strip()


def std_cases():
    """(name, module, body of the round) of the public functions of std"""
    for module in sorted(f[:-4] for f in os.listdir(f"{HERE}/../std") if f.endswith(".fdg")):
        if module in SKIP:
            continue
        for name, types, result in signatures(module):
            full = f"{module}.{name}"
            if full in SKIP:
                continue
            args = [VALUES.get(f"{module}.{t}", VALUES.get(t)) for t in types]
            if full in ROUND:
                yield f"std, {full}", module, ROUND[full] + "\n\t\tt += 1"
                continue
            if full not in CALLS and None in args:
                yield f"std, {full}", module, "?" + ", ".join(types)
                continue
            call = CALLS.get(full) or f"{full}({', '.join(args)})"
            call += "?" if result.endswith("!") or result.startswith("!") else ""
            yield f"std, {full}", module, (f"let z = {call}" if result not in ("", "!") else call) + "\n\t\tt += 1"


def value_cases():
    for kind, (ty, _, size, ways) in TYPES.items():
        for way, value in ways.items():
            for place, (before, store, last) in PLACES.items():
                put = lambda s: re.sub(r"\bV\b", lambda _: value, s.replace("SIZE(z)", size.replace("X", "z")).replace("TYPE", ty).replace("KIND", kind))
                yield f"{kind}, {way}, {place}", put(before), put(store), size.replace("X", put(last)) if last else "t"
    for name, body in BODIES.items():
        yield name, "var t = 0", body, "t"
    yield ("a function invokes a private callback field", "let h = Handler { read: row => len(row) }\n\tvar t = 0",
           "t += apply_row(h, i)", "t")
    yield ("a function replaces a text on a row", 'let p = Panel { rows: map(range(0, 3), x => Label { text: "start" }) }\n\tvar t = 0',
           "t += label_width(p, i)", "t")


# The program tells its own peak, so that what the compiler needed before does not count. On macOS that is the footprint:
# the resident memory lacks what a loaded machine has packed or moved out.
PEAK = """link "c"
extern fn getpid() -> int
extern fn proc_pid_rusage(pid: int, kind: int, out: [long]) -> int

fn peak() -> long {
	let r: [long] = array(64, 0)
	if proc_pid_rusage(getpid(), 4, r) != 0 { exit(3) }
	return r[30]
}
""" if sys.platform == "darwin" else """link "c"
extern fn getrusage(who: int, out: [long]) -> int

fn peak() -> long {
	let r: [long] = array(64, 0)
	if getrusage(0, r) != 0 { exit(3) }
	return r[4]*1024
}
"""
# the peak of a case after some rounds and after four times as many
MAIN = """fn main() {
	let c = int(args()[0])
	let n = int(args()[1])
	MAKE
	rounds(c, n, d)?
	let few = peak()
	rounds(c, 4*n, d)?
	print($"peak {few} {peak()}")
}
"""


def source(uses, head, cases, make):
    """a program whose first argument picks a case; `make` gives the Data that all cases get"""
    out = [f"use {u}\n" for u in uses] + [PEAK, head]
    for i, (_, before, body, last) in enumerate(cases):
        out.append(f"fn case{i}(n: int, d: Data) -> ! {{\n\t{before}\n\tfor i in 0..n {{\n\t\t{body}\n\t}}\n\tprint({last})\n}}\n")
    out.append("fn rounds(c: int, n: int, d: Data) -> ! {\n" + "\n".join(f"\tif c == {i} {{ case{i}(n, d)? }}" for i in range(len(cases))) + "\n}\n")
    out.append(MAIN.replace("MAKE", make))
    return "\n".join(out)


def programs(fledge, d):
    """(cases, text) of each program: one for each type, one for each module of std"""
    for kind in [*TYPES, "a function"]:
        cases = [c for c in value_cases() if c[0].startswith(kind + (", " if kind in TYPES else ""))]
        own = []
        if kind == "a function":
            own.append("""struct Handler {
	read: fn([int]) -> int
}

fn apply_row(h: Handler, i: int) -> int {
	return h.read(array(10, i))
}

struct Label {
	text: str
}

struct Panel {
	rows: [Label]
}

struct LinkNode {
	size: int
	next: LinkNode?
}

struct LinkPile {
	top: LinkNode?
}

// stores through a local name of the parameter: the next of the node it gets
fn link_push(p: LinkPile, link: LinkNode?) {
	if let n = link {
		n.next = p.top
		p.top = link
	}
}

fn link_top(p: LinkPile) -> int {
	if let n = p.top {
		return n.size
	}
	return 0
}

fn label_width(p: Panel, i: int) -> int {
	let row = p.rows[i%3]
	row.text = str(i)+slice(row.text, len(row.text)-2, len(row.text))
	return len(row.text)
}
""")
        for k, (ty, empty, _, _) in TYPES.items():
            own.append(f"struct W_{k} {{\n\tv: {ty}\n}}\n\nvar g_{k}: {ty} = {empty}\n\nfn none_{k}() -> {ty} {{\n\tlet e: {ty} = {empty}\n\treturn e\n}}\n\nfn put_{k}(w: W_{k}, v: {ty}) {{ w.v = v }}\n"
                       f"\nfn putm_{k}(m: {{str: {ty}}}, k: str, v: {ty}) {{ m[k] = v }}\n"
                       f"\nstruct C_{k} {{\n\tm: {{int: {ty}}}\n\tn: int\n}}\n"
                       f"\nfn putc_{k}(c: C_{k}, v: {ty}) {{\n\tif len(c.m)>=40 {{\n\t\tremove(c.m, c.n%50)\n\t}}\n\tc.m[c.n%50] = v\n\tc.n += 1\n}}\n")
        yield cases, source(["json"], HEAD + "\n" + "\n".join(own), cases,
                            'let text = "a banana and an ananas"\n\tlet d = Data { base: range(0, 10), text: text, words: split(text, " "), dict: {"one": 1, "two": 2}, grid: [[1, 2], [3]] }')
    by = {}
    for name, module, body in std_cases():
        by.setdefault(module, []).append((name, "var t = 0", body, "t"))
    for module, cases in by.items():
        fields, make = DATA.get(module, ("one: int", "one: 1"))
        # what is only for the code of the module itself
        with open(f"{d}/names.fdg", "w") as f:
            f.write(f"use {module}\n\nfn main() {{\n" + "".join(f"\tprint({c[0][5:]}())\n" for c in cases) + "}\n")
        said = subprocess.run([fledge, "check", f"{d}/names.fdg"], capture_output=True, text=True).stdout
        private = set(re.findall(r"`([\w.]+)` is only for the code of the standard module", said))
        cases = [c for c in cases if c[0][5:] not in private]
        missing = [f"{c[0][5:]}({c[2][1:]})" for c in cases if c[2][0] == "?"]
        if missing:
            sys.exit("FAIL no arguments for these functions of std; add them to tests/growth.py (VALUES, CALLS or SKIP): " + "; ".join(missing))
        uses = {module} | set(re.findall(r"\b(json|vector|zip|fs)\.", fields + make + "\n" + "\n".join(c[2] for c in cases)))
        yield cases, source(sorted(uses), f"struct Data {{\n\t{fields}\n}}\n" + HELP.get(module, ""), cases, SETUP.get(module, "") + f"let d = Data {{ {make} }}")


# seconds for one run of one case. process.run and pipe start 16,000 programs in one run, for which
# the virtual Macs of CI once needed over 240 s: 15 ms each, with other cases beside them
TIME = 600


def run(cmd):
    """the output of a program and whether it went well; in a folder of its own, also for temporary files"""
    with tempfile.TemporaryDirectory() as d:
        try:
            p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, cwd=d, env=dict(os.environ, TMPDIR=d), timeout=TIME)
        except subprocess.TimeoutExpired as e:
            return (e.stdout or b"") + f" stopped after {TIME} s".encode(), False
    return p.stdout, p.returncode == 0


def rounds_of(name):
    return FEW.get(name[5:], FEW.get(name[5:].split(".")[0], ROUNDS)) if name.startswith("std, ") else ROUNDS


def limit(name):
    """bytes per round from which a case counts as growing; more for cases with few rounds, where NOISE weighs more"""
    room = ROOM.get(name[5:], ROOM.get(name[5:].split(".")[0], NOISE)) if name.startswith("std, ") else NOISE
    return max(LIMIT, room / rounds_of(name))


def verdict(name, kept, known):
    """What is wrong with a case that keeps this many bytes per round, where the list says known (None: not listed)"""
    # between flat and growing lies a gap, so that a case close to the limit is not once this and once that
    if known is None:
        return f"the loop keeps {round(kept)} bytes per round" if kept > 1.5 * limit(name) else ""
    if kept > known * 1.5 + 2 * limit(name):
        return f"the loop keeps {round(kept)} bytes per round, {known} before"
    return "no longer grows; take it out of the list: python3 tests/growth.py FLEDGE --update" if kept <= limit(name) / 4 else ""


def measure(fledge, modes, part, d, known, update):
    """{(mode, case): bytes kept per round}, and what failed"""
    kept, bad, work = {}, [], []
    for k, (cases, text) in enumerate(programs(fledge, d)):
        if not any(part in c[0] for c in cases):
            continue
        f = f"{d}/growth{k}.fdg"
        with open(f, "w") as out:
            out.write(text)
        for mode in modes:
            cmd = {"release": [f"{d}/growth{k}"], "run": [fledge, "run", f], "interpret": [fledge, "run", "--interpret", f]}[mode]
            work.append((mode, cases, cmd, [fledge, "build", "--release", f, "-o", f"{d}/growth{k}"] if mode == "release" else [fledge, "check", f]))
    def prepare(w):
        r = subprocess.run(w[3], capture_output=True, text=True)
        if r.returncode:
            bad.append(f"FAIL {w[1][0][0]}, {w[0]}: {(r.stdout + r.stderr)[:1500]}")
        return not r.returncode
    def once(w, times):
        """bytes kept per round, or None if the program failed"""
        mode, name, cmd, i = w
        n = rounds_of(name) * times
        out, ok = run(cmd + [str(i), str(n)])
        m = re.search(rb"^peak (\d+) (\d+)$", out, re.M)
        if not ok or not m or out.split()[:1] in ([b"0"], [b"peak"]):
            bad.append(f"FAIL {name}, {mode}: {out[-400:].decode(errors='replace')}")
            return None
        return max(0, int(m[2]) - int(m[1])) / (3 * n)
    def one(w):
        k = w[:2]
        b = once(w, 1)
        if b is not None and (verdict(k[1], b, known.get(k)) or update and b > limit(k[1])):
            # an allocator that warms up looks like growth at first: what is kept must stay the same with more rounds
            more = once(w, 4)
            b = None if more is None else more if b <= limit(k[1]) or more > b / 2 else 0
        if b is not None:
            kept[k] = b
    with ThreadPoolExecutor(4) as ex:
        good = list(ex.map(prepare, work))
        list(ex.map(one, [(mode, c[0], cmd, i) for (mode, cases, cmd, _), g in zip(work, good) if g for i, c in enumerate(cases) if part in c[0]]))
    return kept, bad


def main():
    a = sys.argv[1:]
    update = "--update" in a and not a.remove("--update")
    modes = MODES
    if "--mode" in a:
        i = a.index("--mode")
        modes = a[i + 1].split(",")
        del a[i:i + 2]
    if sys.platform != "darwin":
        print("SKIP growth: the list was measured on macOS, and other systems count memory in another way")
        return 0
    part = a[1] if len(a) > 1 else ""
    known = {}
    if os.path.exists(KNOWN):
        for l in open(KNOWN):
            if l.strip() and l[0] != "#":
                mode, b, name = l.rstrip("\n").split(" ", 2)
                known[mode, name] = int(b)
    with tempfile.TemporaryDirectory() as d:
        kept, bad = measure(os.path.abspath(a[0]), modes, part, d, known, update)
    grows = {k: round(b) for k, b in kept.items() if b > limit(k[1])}
    if update:
        new = {k: b for k, b in known.items() if k not in kept} | grows
        with open(KNOWN, "w") as f:
            f.write("# What still grows with the rounds of a loop (tests/growth.py): mode, bytes kept per round, case.\n")
            f.writelines(f"{m} {b} {n}\n" for (m, n), b in sorted(new.items(), key=lambda x: (MODES.index(x[0][0]), x[0][1])))
        print("\n".join(bad + [f"growth: {len(grows)} of {len(kept)} cases grow; tests/growth_known.txt is written"]))
        return bool(bad)
    for k, b in sorted(kept.items()):
        if verdict(k[1], b, known.get(k)):
            bad.append(f"FAIL {k[1]}, {k[0]}: {verdict(k[1], b, known.get(k))}")
    # The pass threshold has a margin. Keep the measurements and the list distinct.
    listed = len(kept.keys() & known.keys())
    print("\n".join(bad) or f"growth: ok, {len(kept) - len(grows)} of {len(kept)} cases flat, {len(grows)} above threshold, {listed} listed")
    for mode, name in sorted(grows.keys() - known.keys()):
        print(f"above threshold, unlisted: {name}, {mode}: {kept[mode, name]:.2f} bytes per round (threshold {limit(name):g})")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
