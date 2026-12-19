"""For tests/deep.sh: code and JSON that go very deep, as a program may write them. Long chains work in every mode;
what is too deep is FDG0002, with the same limit on every system, and no command ends by a signal. Usage: deep.py FLEDGE DIR"""
import json, os, subprocess, sys

fledge, tmp = sys.argv[1:3]
bad = 0
env = {k: v for k, v in os.environ.items() if k not in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL")}


def fail(*a):
    global bad
    bad += 1
    print("FAIL", *a)


def run(args, text=None, small=False):
    """`small`: with a main stack of 512 KB, as a thread of a host program may have"""
    cmd = [fledge, *args]
    if small:
        cmd = ["bash", "-c", 'ulimit -s 512; exec "$@"', "x", *cmd]
    p = subprocess.run(cmd, cwd=tmp, env=env, capture_output=True, text=True, encoding="utf-8", input=text, timeout=600)
    return p.returncode, p.stdout, p.stderr


def put(name, text):
    with open(os.path.join(tmp, name), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def body(text):
    return "fn main() {\n" + text + "\n}\n"


# ---- chains that work: what a program prints with n links ----
chains = {
    "sum": lambda n: (body(f"\tlet a = 1\n\tprint({'a+' * n}a)"), str(n + 1)),
    "numbers": lambda n: (body(f"\tprint({'1+' * n}1)"), str(n + 1)),
    "text": lambda n: (body(f"\tlet a = \"x\"\n\tprint(len({'a+' * n}a))"), str(n + 1)),
    "and": lambda n: (body(f"\tlet a = true\n\tprint({'a&&' * n}a)"), "true"),
    "fields": lambda n: ("struct N {\n\tnext: [N]\n\tv: int\n}\n" + body(f"\tvar a = N {{ next: [], v: 7 }}\n\tpush(a.next, a)\n\tprint(a{'.next[0]' * n}.v)"), "7"),
    "else if let": lambda n: ("fn same(a: int, b: int) -> int? {\n\tif a==b { return a }\n\treturn none\n}\n" + body("\tlet a = " + str(n) + "\n\tif let v = same(a, 0) {\n\t\tprint(v)\n\t}" + "".join(f" else if let v = same(a, {i}) {{\n\t\tprint(v)\n\t}}" for i in range(1, n + 1))), str(n)),
    "else if": lambda n: (body("\tlet a = " + str(n) + "\n\tif a==0 {\n\t\tprint(0)\n\t}" + "".join(f" else if a=={i} {{\n\t\tprint({i})\n\t}}" for i in range(1, n + 1))), str(n)),
}
for name, make in chains.items():
    text, want = make(2000)
    put("c.fdg", text)
    for cmd in (["check"], ["run"], ["run", "--interpret"], ["build", "-o", "out"], ["build", "--release", "-o", "out"], ["lint"]):
        code, out, err = run([*cmd, "c.fdg"])
        if cmd[0] == "build" and code == 0:
            p = subprocess.run([os.path.join(tmp, "out")], capture_output=True, text=True)
            code, out, err = p.returncode, p.stdout, p.stderr
        if code != 0 or cmd[0] in ("run", "build") and out.strip() != want:
            fail(name, "of 2000,", " ".join(cmd) + ":", code, out[:200], err[:300])
    code, out, err = run(["fmt", "c.fdg"])
    code, out, err = run(["fmt", "--check", "c.fdg"]) if code == 0 else (code, out, err)
    if code != 0:
        fail(name, "fmt:", code, out[:200], err[:300])

# ---- too deep: an error, in every command ----
deep = {
    "sum": lambda n: body(f"\tlet a = 1\n\tprint({'a+' * n}a)"),
    "else if": lambda n: body("\tlet a = 1\n\tif a==2 {\n\t}" + " else if a==3 {\n\t}" * n),
    "else if let": lambda n: "fn none_of(a: int) -> int? {\n\tif a==0 { return a }\n\treturn none\n}\n" + body("\tlet a = 1\n\tif a==2 {\n\t}" + " else if let v = none_of(a) {\n\t\tprint(v)\n\t}" * n),
    "fields": lambda n: body(f"\tlet a = 1\n\tprint(a{'.b' * n})"),
    "brackets": lambda n: body(f"\tprint({'(' * n}1{')' * n})"),
    "open brackets": lambda n: body("\tprint(" + "(" * n),
    "minus": lambda n: body(f"\tlet a = 1\n\tprint({'- ' * n}a)"),
    "not": lambda n: body(f"\tlet a = true\n\tprint({'!' * n}a)"),
    "calls": lambda n: "fn f(a: int) -> int {\n\treturn a\n}\n" + body(f"\tprint({'f(' * n}1{')' * n})"),
    "arrays": lambda n: body(f"\tlet a = {'[' * n}1{']' * n}"),
    "index": lambda n: body(f"\tlet a = [0]\n\tprint({'a[' * n}0{']' * n})"),
    "lambdas": lambda n: body(f"\tlet a = map([1], {'x => ' * n}1)"),
    "strings": lambda n: body("\tlet a = 1\n\tprint(" + '$"{' * n + "a" + '}"' * n + ")"),
    "blocks": lambda n: body("\tlet a = 1\n" + "if a==1 {\n" * n + "print(1)\n" + "}\n" * n),
    "open blocks": lambda n: "fn main() {\n" + "if true {\n" * n,
    "matches": lambda n: body("\tlet a = 1\n" + "match a {\n1 => {\n" * n + "print(1)\n" + "}\n_ => {}\n}\n" * n),
    "array type": lambda n: f"fn f(a: {'[' * n}int{']' * n}) {{\n}}\n" + body("\tprint(1)"),
    "map type": lambda n: f"fn f(a: {'{int: ' * n}int{'}' * n}) {{\n}}\n" + body("\tprint(1)"),
    "function type": lambda n: f"fn f(a: {'fn(' * n}int{')' * n}) {{\n}}\n" + body("\tprint(1)"),
    "result type": lambda n: f"fn f(a: {'fn() -> ' * n}int) {{\n}}\n" + body("\tprint(1)"),
    "generic type": lambda n: "struct B[T] {\n\tv: T\n}\n" + f"fn f(a: {'B[' * n}int{']' * n}) {{\n}}\n" + body("\tprint(1)"),
    "top if": lambda n: 'if target.os=="none" {\n}' + ' else if target.os=="none" {\n}' * n + "\n" + body("\tprint(1)"),
}
for name, make in deep.items():
    put("d.fdg", make(20000))
    for cmd in (["check"], ["run"], ["run", "--interpret"], ["build", "--release", "-o", "out"], ["lint"], ["fix", "--preview"], ["outline"]):
        code, out, err = run([*cmd, "d.fdg"])
        if code not in (0, 1) or "panicked" in err:
            fail(name, "of 20000,", " ".join(cmd) + ":", code, err[:300])
        if cmd[0] in ("check", "run", "build") and not any(e["code"] in ("FDG0002", "FDG0003") for e in json.loads(out).get("errors", [])):
            fail(name, "of 20000,", " ".join(cmd) + ":", code, out[:300])
    if "blocks" not in name and name != "matches":  # their lines would be 20000 tabs long
        code, out, err = run(["fmt", "d.fdg"])
        if code not in (0, 1, 2):
            fail(name, "fmt:", code, err[:300])

# ---- the limits, from both sides: the same numbers on every system ----
CHAIN, NEST = 10_000, 200
links = {"fields": (deep["fields"], CHAIN), "sum": (deep["sum"], CHAIN), "else if": (deep["else if"], CHAIN), "else if let": (deep["else if let"], CHAIN)}
for name, (make, most) in links.items():
    for n, good in ((most, True), (most + 1, False)):
        put("e.fdg", make(n))
        for cmd in (["check"], ["run"], ["run", "--interpret"], ["build", "-o", "out"], ["lint"]):
            code, out, err = run([*cmd, "e.fdg"])
            told = f"too long (more than {CHAIN} links); split it" in out or f"too many `else if` in a row (more than {CHAIN} links)" in out
            if code not in (0, 1) or told == good or not good and "FDG0002" not in out:
                fail(name, "of", n, " ".join(cmd) + ":", code, out[:200], err[:200])
for name, make in chains.items():
    if name == "fields":
        continue  # two links each
    text, want = make(CHAIN)
    put("e.fdg", text)
    for cmd in (["run"], ["run", "--interpret"], ["build", "-o", "out"], ["build", "--release", "-o", "out"]):
        code, out, err = run([*cmd, "e.fdg"])
        if cmd[0] == "build" and code == 0:
            p = subprocess.run([os.path.join(tmp, "out")], capture_output=True, text=True)
            code, out, err = p.returncode, p.stdout, p.stderr
        if code != 0 or out.strip() != want:
            fail(name, "of", CHAIN, " ".join(cmd) + ":", code, out[:200], err[:300])
# how many fit beside the brackets and blocks that are around them in these programs
nested = {"brackets": 197, "minus": 197, "not": 197, "calls": 197, "arrays": 198, "index": 197, "lambdas": 197, "blocks": 197, "matches": 98,
    "array type": 199, "map type": 199, "function type": 199, "result type": 199, "generic type": 99}
for name, most in nested.items():
    for n, good in ((most, True), (most + 1, False)):
        put("e.fdg", deep[name](n))
        for cmd in (["check"], ["run", "--interpret"], ["lint"]):
            code, out, err = run([*cmd, "e.fdg"])
            told = f"nested too deeply (more than {NEST} levels); move the inner part" in out
            if code not in (0, 1) or told == good:
                fail(name, "of", n, " ".join(cmd) + ":", code, out[:200], err[:200])

# ---- four times the links take about four times the processor time, not sixteen times ----
if os.name != "nt":
    import resource

    def seconds(cmd, text):
        put("t.fdg", text)
        best = 1e9
        for _ in range(3):
            a = resource.getrusage(resource.RUSAGE_CHILDREN)
            code, out, err = run([*cmd, "t.fdg"])
            b = resource.getrusage(resource.RUSAGE_CHILDREN)
            if code != 0 and cmd != ["lint"]:
                fail("time of", " ".join(cmd) + ":", code, out[:200], err[:200])
            best = min(best, b.ru_utime + b.ru_stime - a.ru_utime - a.ru_stime)
        return best

    for name, make in chains.items():
        def many(n):  # ten of them, so that the start of the program does not count
            text = make(n)[0]
            return "".join(text[text.index("fn main()"):].replace("main()", f"f{i}()") for i in range(10)) + text[:text.index("fn main()")] + "fn main() {\n" + "".join(f"\tf{i}()\n" for i in range(10)) + "}\n"

        for cmd in (["check"], ["lint"], ["run", "--interpret"], ["run"]):
            small, large = (seconds(cmd, many(n if name != "fields" else n // 2)) for n in (2400, 9600))
            if large > 8 * small:
                fail(name, "with", " ".join(cmd) + f": {small:.2f} s for 2400 links, {large:.2f} s for 9600")

# ---- what is allowed needs no large stack of the caller ----
if os.name != "nt":
    for name, make in deep.items():
        put("s.fdg", make(40 if name == "strings" else 190))
        for cmd in (["check"], ["run", "--interpret"]):
            code, out, err = run([*cmd, "s.fdg"], small=True)
            if code not in (0, 1, 101):
                fail(name, "of 190 with a small stack,", " ".join(cmd) + ":", code, err[:300])
    put("s.fdg", chains["text"](2000)[0])
    for cmd in (["check"], ["run"], ["run", "--interpret"], ["build", "-o", "out"], ["shader", "--target", "wgsl"]):
        code, out, err = run([*cmd, "s.fdg"], small=True)
        if code not in (0, 1):
            fail("a long sum with a small stack,", " ".join(cmd) + ":", code, err[:300])

# ---- the language server: it answers for such files, and lives on ----
def message(**m):
    t = json.dumps({"jsonrpc": "2.0", **m})
    return f"Content-Length: {len(t)}\r\n\r\n{t}"


uri = "file:///" + os.path.join(tmp, "l.fdg").replace("\\", "/").lstrip("/")
talk = message(id=1, method="initialize", params={"capabilities": {}})
texts = [make(20000) for make in deep.values()] + [make(2000)[0] for make in chains.values()]
for k, t in enumerate(texts):
    doc = {"uri": uri, "version": k}
    if k == 0:
        talk += message(method="textDocument/didOpen", params={"textDocument": {**doc, "languageId": "fledge", "text": t}})
    else:
        talk += message(method="textDocument/didChange", params={"textDocument": doc, "contentChanges": [{"text": t}]})
    talk += message(id=100 + k, method="textDocument/hover", params={"textDocument": {"uri": uri}, "position": {"line": 2, "character": 3}})
talk += message(id=99, method="shutdown") + message(method="exit")
code, out, err = run(["lsp"], talk)
missing = [k for k in [99, *range(100, 100 + len(texts))] if f'"id":{k}' not in out.replace(" ", "")]
if code != 0 or missing:
    fail("lsp:", code, "no answer to", missing, err[:300])

# ---- JSON: a program that reads it, the configuration of a package, a message to `fledge mcp` ----
put("j.fdg", "use json\nuse config\n\nstruct T {\n\tkids: [T]\n}\n\nfn main() {\n\tlet open = join(array(100000, \"[\"), \"\")\n\tif let v = json.parse(open) { print(\"read\") } else { print(\"refused\") }\n"
    "\tif let v = json.read(T, join(array(100000, \"{\\\"kids\\\":[\"), \"\")) { print(\"read\") } else { print(\"refused\") }\n"
    "\tif let v = config.parse_toml(\"a = \"+open) { print(\"read\") } else { print(\"refused\") }\n}\n")
for cmd in (["run"], ["run", "--interpret"]):
    code, out, err = run([*cmd, "j.fdg"])
    if code != 0 or out.split() != ["refused"] * 3:
        fail("json,", " ".join(cmd) + ":", code, out[:300], err[:300])
for name, text in (("fledge.toml", "[dependencies]\na = " + "{ a = " * 20000), ("fledge.lock", "[[package]]\nname = " + "[" * 20000)):
    put("fledge.toml", "[package]\nname = \"p\"\nversion = \"1.0.0\"\n")
    put(name, text)
    put("p.fdg", body("\tprint(1)"))
    for cmd in (["fetch"], ["check", "p.fdg"]):
        code, out, err = run(cmd)
        if code not in (0, 1):
            fail(name, " ".join(cmd) + ":", code, err[:300])
    os.remove(os.path.join(tmp, name))
code, out, err = run(["mcp"], '{"jsonrpc":"2.0","id":1,"method":"ping","params":' + "[" * 20000 + "]" * 20000 + "}\n" + '{"jsonrpc":"2.0","id":2,"method":"ping"}\n')
if code != 0 or '"id":2' not in out.replace(" ", ""):
    fail("mcp:", code, out[:300], err[:300])
sys.exit(bad != 0)
