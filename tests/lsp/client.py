#!/usr/bin/env python3
"""Drives `fledge lsp` over stdio with JSON-RPC and checks its answers. Usage: client.py FLEDGE DIR
DIR is an empty folder for the test files. Prints FAIL lines and exits 1 on a failure."""
import json, os, pathlib, subprocess, sys, threading, queue

fledge, d = os.path.abspath(sys.argv[1]), sys.argv[2]
bad = 0


def fail(msg):
    global bad
    print("FAIL", msg)
    bad = 1


def uri(p):
    # file:///C:/a/b on Windows (MSYS gives C:/... with backslashes from os.path.join), file:///a/b elsewhere
    return pathlib.Path(p).as_uri()


main_src = """use shapes

// a point on the plane
struct P {
\tx: int
\ty: f64
}

fn twice(n: int) -> int {
\treturn n * 2
}

fn main() {
\tlet p = P { x: 1, y: 2.0 }
\tlet k = twice(p.x)
\tprint(k + shapes.area(3))
\tprint(p.y)
}
"""
shapes_src = """// area of a square
fn area(n: int) -> int {
\treturn n * n
}
"""
with open(os.path.join(d, "main.fdg"), "w") as f:
    f.write(main_src)
with open(os.path.join(d, "shapes.fdg"), "w") as f:
    f.write(shapes_src)
main = os.path.join(d, "main.fdg")
shapes = os.path.join(d, "shapes.fdg")

proc = subprocess.Popen([fledge, "lsp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
msgs = queue.Queue()


def reader():
    out = proc.stdout
    while True:
        line = out.readline()
        if not line:
            msgs.put(None)
            return
        n = None
        while line.strip():
            k, _, v = line.decode().partition(":")
            if k.lower() == "content-length":
                n = int(v)
            line = out.readline()
        msgs.put(json.loads(out.read(n)))


threading.Thread(target=reader, daemon=True).start()
nid = [0]
notes = []


def send(m):
    b = json.dumps(m).encode()
    proc.stdin.write(b"Content-Length: %d\r\n\r\n" % len(b) + b)
    proc.stdin.flush()


def request(method, params):
    nid[0] += 1
    send({"jsonrpc": "2.0", "id": nid[0], "method": method, "params": params})
    while True:
        m = msgs.get(timeout=20)
        if m is None:
            fail(f"server ended during {method}")
            sys.exit(1)
        if m.get("id") == nid[0]:
            if "error" in m:
                fail(f"{method}: {m['error']}")
            return m.get("result")
        notes.append(m)


def notify(method, params):
    send({"jsonrpc": "2.0", "method": method, "params": params})


def diagnostics(u, version=None):
    """The diagnostics published for u, for this version of the text if given."""
    while True:
        for m in reversed(notes):
            if m.get("method") == "textDocument/publishDiagnostics" and m["params"]["uri"] == u and version in (None, m["params"].get("version")):
                notes.clear()
                return m["params"]["diagnostics"]
        m = msgs.get(timeout=20)
        if m is None:
            fail("server ended")
            sys.exit(1)
        notes.append(m)


def pos(text, needle, k=0, nth=0):
    """Position of needle (+k characters) in text."""
    at = -1
    for _ in range(nth + 1):
        at = text.index(needle, at + 1)
    at += k
    line = text.count("\n", 0, at)
    return {"line": line, "character": at - (text.rfind("\n", 0, at) + 1)}


def doc(u):
    return {"textDocument": {"uri": u}}


init = request("initialize", {"processId": None, "rootUri": uri(d), "capabilities": {}})
caps = init["capabilities"]
for c in ["hoverProvider", "definitionProvider", "documentSymbolProvider", "documentFormattingProvider", "codeActionProvider", "completionProvider"]:
    if not caps.get(c):
        fail(f"capability {c} missing: {caps}")
notify("initialized", {})

# a clean file: no diagnostics
notify("textDocument/didOpen", {"textDocument": {"uri": uri(main), "languageId": "fledge", "version": 1, "text": main_src}})
ds = diagnostics(uri(main))
if ds:
    fail(f"diagnostics on a good file: {ds}")

# hover with types
def hover(needle, k=0, nth=0):
    r = request("textDocument/hover", {**doc(uri(main)), "position": pos(main_src, needle, k, nth)})
    return r["contents"]["value"] if r else ""

h = hover("let k", 4)
if "k: int" not in h:
    fail(f"hover on k: {h!r}")
h = hover("p.y", 2)
if "y: f64" not in h:
    fail(f"hover on field y: {h!r}")
h = hover("twice(p", 1)
if "fn twice(n: int) -> int" not in h:
    fail(f"hover on twice: {h!r}")
h = hover("area(3", 1)
if "fn area(n: int) -> int" not in h or "area of a square" not in h:
    fail(f"hover on shapes.area: {h!r}")
h = hover("P {", 0, 1)
if "struct P" not in h or "a point on the plane" not in h:
    fail(f"hover on P: {h!r}")

# go to definition
def definition(needle, k=0, nth=0):
    return request("textDocument/definition", {**doc(uri(main)), "position": pos(main_src, needle, k, nth)})

r = definition("twice(p", 1)
if not r or r["uri"] != uri(main) or r["range"]["start"] != pos(main_src, "twice(n"):
    fail(f"definition of twice: {r}")
r = definition("k + shapes")
if not r or r["range"]["start"] != pos(main_src, "k = twice"):
    fail(f"definition of local k: {r}")
r = definition("p.x", 2)
if not r or r["range"]["start"] != pos(main_src, "x: int"):
    fail(f"definition of field x: {r}")
r = definition("area(3", 1)
if not r or r["uri"] != uri(shapes) or r["range"]["start"] != {"line": 1, "character": 3}:
    fail(f"definition of shapes.area: {r}")
r = definition("n * 2")
if not r or r["range"]["start"] != pos(main_src, "n: int"):
    fail(f"definition of parameter n: {r}")
r = definition("use shapes", 5)
if not r or r["uri"] != uri(shapes):
    fail(f"definition of use shapes: {r}")

# document symbols
syms = request("textDocument/documentSymbol", doc(uri(main)))
names = [s["name"] for s in syms]
if names != ["P", "twice", "main"]:
    fail(f"symbols: {names}")
else:
    if [c["name"] for c in syms[0]["children"]] != ["x", "y"]:
        fail(f"fields of P: {syms[0]}")
    if syms[1]["range"]["end"]["line"] != 10:
        fail(f"range of twice: {syms[1]['range']}")

# completion: module functions, fields
version = [1]


def complete(text, needle, k):
    version[0] += 1
    notify("textDocument/didChange", {"textDocument": {"uri": uri(main), "version": version[0]}, "contentChanges": [{"text": text}]})
    r = request("textDocument/completion", {**doc(uri(main)), "position": pos(text, needle, k)})
    return [i["label"] for i in r["items"]]

t = main_src.replace("\tprint(p.y)\n", "\tprint(p.y)\n\tshapes.\n")
labels = complete(t, "shapes.\n", 7)
if "area" not in labels:
    fail(f"completion after shapes.: {labels}")
t = main_src.replace("\tprint(p.y)\n", "\tprint(p.y)\n\tprint(p.)\n")
labels = complete(t, "p.)", 2)
if sorted(labels) != ["x", "y"]:
    fail(f"completion after p.: {labels}")
# names with _ are names like any other; a file under internal/ is offered only where it can be used
os.makedirs(os.path.join(d, "shapes", "internal"))
with open(os.path.join(d, "shapes", "internal", "inner.fdg"), "w") as f:
    f.write("fn secret() -> int {\n\treturn 1\n}\n")
with open(os.path.join(d, "under.fdg"), "w") as f:
    f.write("struct _S {\n\t_a: int\n}\n\nfn _make() -> _S {\n\treturn _S { _a: 1 }\n}\n")
both = main_src.replace("use shapes\n", "use shapes\nuse under\n").replace("\tprint(p.y)\n", "\tlet u = under._make()\n\tprint(u._a)\n")
if "under" not in complete(both, "\tprint(u._a)", 1):
    fail("completion has no `under`")
inner = both.replace("use under\n", "use under\nuse shapes/internal/inner\n")
for text, line, want in [(both, "under.", ["_S", "_make"]), (both, "print(u.)", ["_a"]), (inner, "inner.", [])]:
    labels = complete(text.replace("\tprint(u._a)\n", f"\tprint(u._a)\n\t{line}\n"), f"\t{line}\n", len(line.rstrip(")")) + 1)
    if sorted(labels) != want:
        fail(f"completion after {line}: {labels}")
std = main_src.replace("use shapes\n", "use shapes\nuse window\n").replace("\tprint(p.y)\n", "\tlet w = window.offscreen(2, 2)?\n\tprint(w.width)\n")
if "window" not in complete(std, "\tprint(w.width)", 1):
    fail("completion has no `window`")
for line, want, never in [("window.", "open", "_open"), ("print(w.)", "width", "_h")]:
    labels = complete(std.replace("\tprint(w.width)\n", f"\tprint(w.width)\n\t{line}\n"), f"\t{line}\n", len(line.rstrip(")")) + 1)
    if want not in labels or never in labels:
        fail(f"completion after {line}: {labels}")
if "secret" in complete(inner, "\tprint(u._a)", 1):
    fail("completion offers `secret` of an internal file")
t = main_src
labels = complete(t, "\tprint(p.y)", 1)
for want in ["twice", "P", "shapes", "len", "let", "p", "k"]:
    if want not in labels:
        fail(f"completion has no {want}: {labels[:30]}")
diagnostics(uri(main), version[0])

t0 = main_src
# a loop over a stream: its variable and the stream, and nothing of the calls the loop makes itself
main_src = """struct Count { at: int, end: int }

fn next(c: Count) -> str? {
\tif c.at>=c.end { return none }
\tc.at += 1
\treturn str(c.at)
}

fn count(n: int) -> Count { return Count { at: 0, end: n } }

fn main() {
\tfor item in count(3) {
\t\tprint(item)
\t}
}
"""
t = main_src.replace("\t\tprint(item)\n", "\t\tprint(item)\n\t\tit\n")
labels = complete(t, "\t\tit\n", 4)
if "item" not in labels or any(x.startswith("for ") for x in labels):
    fail(f"completion in a stream loop: {labels[:30]}")
labels = complete(main_src, "\t\tprint(item)", 2)
if "item" not in labels or "for q" in labels:
    fail(f"completion in a stream loop: {labels[:30]}")
if diagnostics(uri(main), version[0]):
    fail("a stream loop is not clean")
for needle, k, nth in (("item in", 0, 0), ("(item)", 1, 0)):
    h = hover(needle, k, nth)
    if "item: str" not in h:
        fail(f"hover on the variable of a stream loop: {h!r}")
h = hover("count(3", 1)
if "fn count(n: int) -> Count" not in h:
    fail(f"hover on the stream: {h!r}")
r = definition("(item)", 1)
if not r or r["range"]["start"] != pos(main_src, "item in"):
    fail(f"definition of a stream loop's variable: {r}")
main_src = t0
version[0] = 9

# an error with a fix: diagnostics, a code action, and fix-all
bad_src = main_src.replace("let k = twice(p.x)", "let k = twise(p.x)")
notify("textDocument/didChange", {"textDocument": {"uri": uri(main), "version": 10}, "contentChanges": [{"text": bad_src}]})
ds = diagnostics(uri(main), 10)
if len(ds) != 1 or ds[0]["code"] != "FDG0005" or ds[0]["severity"] != 1 or ds[0]["range"]["start"] != pos(bad_src, "twise"):
    fail(f"diagnostics for twise: {ds}")
# the same as `fledge check`
with open(os.path.join(d, "bad.fdg"), "w") as f:
    f.write(bad_src)
chk = json.loads(subprocess.run([fledge, "check", os.path.join(d, "bad.fdg")], capture_output=True, text=True, cwd=d).stdout)
if ds and (chk["errors"][0]["message"] != ds[0]["message"] or int(chk["errors"][0]["at"].split(":")[0]) != ds[0]["range"]["start"]["line"] + 1):
    fail(f"lsp {ds} differs from check {chk}")
acts = request("textDocument/codeAction", {**doc(uri(main)), "range": ds[0]["range"] if ds else {}, "context": {"diagnostics": ds}})
quick = [a for a in acts if a["kind"] == "quickfix"]
if len(quick) != 1 or quick[0]["edit"]["changes"][uri(main)][0]["newText"] != "twice":
    fail(f"code actions: {acts}")
fixall = [a for a in acts if a["kind"].startswith("source.fixAll")]
if len(fixall) != 1 or fixall[0]["edit"]["changes"][uri(main)][0]["newText"] != main_src:
    fail(f"fix all: {fixall}")

# a warning (FDG2002) has severity 2
warn_src = main_src.replace("print(p.y)", 'print("{k}")')
notify("textDocument/didChange", {"textDocument": {"uri": uri(main), "version": 11}, "contentChanges": [{"text": warn_src}]})
ds = diagnostics(uri(main), 11)
if len(ds) != 1 or ds[0]["severity"] != 2 or ds[0]["code"] != "FDG2002":
    fail(f"warning: {ds}")

# a parse error and a lexer error do not stop the server
for i, src in enumerate(["fn main( {\n", 'fn main() {\n\tlet s = "abc\n}\n', "", "fn main() {\n\tlet x = [1, 2\n"]):
    notify("textDocument/didChange", {"textDocument": {"uri": uri(main), "version": 20 + i}, "contentChanges": [{"text": src}]})
    ds = diagnostics(uri(main), 20 + i)
    if src and not ds:
        fail(f"no diagnostics for {src!r}")
    request("textDocument/hover", {**doc(uri(main)), "position": {"line": 0, "character": 3}})
    request("textDocument/documentSymbol", doc(uri(main)))
    request("textDocument/completion", {**doc(uri(main)), "position": {"line": 1, "character": 1}})

# formatting, with non-ASCII text before the change
ugly = 'fn main() {\n  let s = "ü😀"\n        print(s)\n}\n'
notify("textDocument/didChange", {"textDocument": {"uri": uri(main), "version": 30}, "contentChanges": [{"text": ugly}]})
edits = request("textDocument/formatting", {**doc(uri(main)), "options": {"tabSize": 4, "insertSpaces": False}})
if len(edits) != 1 or edits[0]["newText"] != 'fn main() {\n\tlet s = "ü😀"\n\tprint(s)\n}\n' or edits[0]["range"]["end"] != {"line": 4, "character": 0}:
    fail(f"formatting: {edits}")
if request("textDocument/formatting", {**doc(uri(main)), "options": {}}) is None:
    fail("formatting gave null")

# UTF-16 columns: an error after an emoji
emoji = 'fn main() {\n\tprint("😀" + nope)\n}\n'
notify("textDocument/didChange", {"textDocument": {"uri": uri(main), "version": 31}, "contentChanges": [{"text": emoji}]})
ds = diagnostics(uri(main), 31)
if not ds or ds[0]["range"]["start"] != {"line": 1, "character": 14}:
    fail(f"utf-16 column: {ds}")

# unknown request: an error, and the server goes on
nid[0] += 1
send({"jsonrpc": "2.0", "id": nid[0], "method": "textDocument/unknownThing", "params": {}})
while True:
    m = msgs.get(timeout=20)
    if m.get("id") == nid[0]:
        if m.get("error", {}).get("code") != -32601:
            fail(f"unknown method: {m}")
        break

# the text of another open file counts, not the one on disk
notify("textDocument/didChange", {"textDocument": {"uri": uri(main), "version": 40}, "contentChanges": [{"text": main_src}]})
if diagnostics(uri(main), 40):
    fail("main.fdg not clean again")
notify("textDocument/didOpen", {"textDocument": {"uri": uri(shapes), "languageId": "fledge", "version": 1, "text": shapes_src.replace("area", "surface")}})
notify("textDocument/didSave", doc(uri(shapes)))
ds = diagnostics(uri(main), 40)
if not ds or "area" not in ds[0]["message"]:
    fail(f"edit of shapes.fdg not seen in main.fdg: {ds}")
notify("textDocument/didClose", doc(uri(shapes)))
notify("textDocument/didSave", doc(uri(main)))
if diagnostics(uri(main), 40):
    fail("main.fdg not clean after closing shapes.fdg")

notify("textDocument/didClose", doc(uri(main)))
if diagnostics(uri(main)) != []:
    fail("diagnostics not cleared on close")
request("shutdown", None)
notify("exit", None)
try:
    code = proc.wait(timeout=10)
except subprocess.TimeoutExpired:
    proc.kill()
    code = -1
    fail("server did not exit")
if code != 0:
    fail(f"exit code {code}")
if not bad:
    print("lsp tests passed")
sys.exit(bad)
