"""For tests/many_errors.sh. Usage: check.py FLEDGE DIR"""
import json, os, re, subprocess, sys

fledge, tmp = sys.argv[1:3]
bad = 0


def ok(what, good, *more):
    global bad
    if not good:
        bad += 1
        print("FAIL", what, *(str(m)[:400] for m in more))


def run(*args, text=None):
    p = subprocess.run([fledge, *args], cwd=tmp, capture_output=True, text=True, encoding="utf-8", input=text, timeout=300)
    return p.returncode, p.stdout, p.stderr


def put(name, text):
    with open(os.path.join(tmp, name), "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def line(e):
    return int(re.match(r"\d+", e["at"])[0])


# ---- 120 errors: 50 are shown, the first ones, in the order of the file ----
body = "".join(f"\tprint(none{i})\n" for i in range(120))
put("a.fdg", "fn main() {\n" + body + "}\n")
code, out, _ = run("check", "a.fdg")
j = json.loads(out)
ok("120 errors", code == 1 and len(j["errors"]) == 50 and j["errors_total"] == 120, out)
ok("the first ones", [line(e) for e in j["errors"]] == list(range(2, 52)), out)
ok("a quote", j["errors"][0]["source"] == "print(none0)" and "source_from" not in j["errors"][0], j["errors"][0])
# the checker looks at structs before functions, and at `use` before both
put("o.fdg", "fn main() {\n\tprint(none)\n}\n\nstruct S {\n\ta: Nope\n}\n\nfn f() {\n\tprint(no)\n}\n")
j = json.loads(run("check", "o.fdg")[1])
ok("the order of the file", [line(e) for e in j["errors"]] == sorted(line(e) for e in j["errors"]) and len(j["errors"]) > 1 and "errors_total" not in j, j)
# one error at 120 places
put("s.fdg", "fn main() {\n" + "\tprint(none)\n" * 120 + "}\n")
j = json.loads(run("check", "s.fdg")[1])
ok("one error at many places", len(j["errors"]) == 1 and j["errors"][0]["more_lines"] == list(range(3, 53)) and j["errors_total"] == 120, j)
# exactly 50: nothing is left out
put("b.fdg", "fn main() {\n" + "".join(f"\tprint(none{i})\n" for i in range(50)) + "}\n")
j = json.loads(run("check", "b.fdg")[1])
ok("50 errors", len(j["errors"]) == 50 and "errors_total" not in j, j)

# ---- warnings have their own 50, and push no error out ----
unused = "".join(f"\tlet v{i} = {i}\n" for i in range(120))
put("w.fdg", "fn main() {\n" + unused + "}\n")
j = json.loads(run("lint", "w.fdg")[1])
ok("120 warnings", len(j["warnings"]) == 50 and j["warnings_total"] == 120, j)
put("x.fdg", "fn main() {\n" + unused + body + "}\n")
for cmd in ("check", "lint"):
    j = json.loads(run(cmd, "x.fdg")[1])
    ok(f"{cmd}: errors after many warnings", len(j["errors"]) == 50 and j["errors_total"] == 120, j)

# ---- `fix`, its preview, `verify` and the language server see all ----
fixable = "fn main() {\n\tlet a = [1]\n" + "".join(f"\tprint(a.len()+{i})\n" for i in range(120)) + "}\n"
put("f.fdg", fixable)
j = json.loads(run("check", "f.fdg")[1])
ok("120 errors with a fix", len(j["errors"]) == 50 and j["errors_total"] == 120, j)
j = json.loads(run("fix", "--preview", "f.fdg")[1])
ok("fix --preview", j["fixed"] == 120, j)
uri = "file:///" + os.path.join(tmp, "f.fdg").replace("\\", "/").lstrip("/")


def message(**m):
    t = json.dumps({"jsonrpc": "2.0", **m})
    return f"Content-Length: {len(t)}\r\n\r\n{t}"


talk = message(id=1, method="initialize", params={"capabilities": {}})
talk += message(method="textDocument/didOpen", params={"textDocument": {"uri": uri, "version": 1, "languageId": "fledge", "text": fixable}})
talk += message(id=2, method="textDocument/hover", params={"textDocument": {"uri": uri}, "position": {"line": 1, "character": 5}})
talk += message(id=3, method="shutdown") + message(method="exit")
code, out, err = run("lsp", text=talk)
found = [json.loads(m) for m in re.split(r"Content-Length: \d+\s+", out) if m.strip()]
found = [len(m["params"]["diagnostics"]) for m in found if m.get("method") == "textDocument/publishDiagnostics"]
ok("the language server", code == 0 and max(found, default=0) == 120, found, err)
j = json.loads(run("fix", "f.fdg")[1])
ok("fix", j["ok"] and j["fixed"] == 120, j)
ok("after fix", run("check", "f.fdg")[0] == 0)
os.makedirs(os.path.join(tmp, "v"), exist_ok=True)
put("v/a.fdg", "fn main() {\n" + body + "}\n")
j = json.loads(run("verify", "v/a.fdg")[1])
ok("verify", j["errors_total"] == 120, j)

# ---- a long line: the part around the place, and where it begins ----
for before, after, what in ((300, 300, "in the middle"), (0, 400, "in front"), (400, 0, "at the end"), (20, 20, "a short line")):
    text = "\tprint(" + '"ä"+' * before + "nope" + '+"ä"' * after + ")"
    put("l.fdg", "fn main() {\n\tprint(1)\n" + text + "\n}\n")
    e = next(e for e in json.loads(run("check", "l.fdg")[1])["errors"] if "nope" in e["message"])
    col = int(re.match(r"3:(\d+)", e["at"])[1])
    q, start = e["source"], e.get("source_from", 2)
    ok(f"long line, {what}: the true place", text[col - 1:col + 3] == "nope", e)
    ok(f"long line, {what}: size", len(q) <= 162, len(q), e)
    ok(f"long line, {what}: cut marks", q.startswith("…") == ("source_from" in e) and (q.strip("…") in text), e)
    ok(f"long line, {what}: the place in the quote", q[q.startswith("…"):][col - start:][:4] == "nope", e)

# ---- a chain of calls that do not exist: each error could quote the whole line, and a fix of half of it ----
put("c.fdg", "fn f(a: int) -> int {\n\treturn a\n}\n\nfn main() {\n\tlet a = 1\n\tprint(a" + ".f()" * 5000 + ")\n}\n")
code, out, _ = run("check", "c.fdg")
j = json.loads(out)
ok("a chain of wrong calls", code == 1 and len(j["errors"]) == 50 and j["errors_total"] == 5000 and len(out) < 100_000, len(out), j.get("errors_total"))
put("g.fdg", "fn main() {\n\tprint((" + '"ab"+' * 1000 + '"c").len())\n}\n')
j = json.loads(run("check", "g.fdg")[1])
ok("a fix too long to show", len(j["errors"]) == 1 and "fix" not in j["errors"][0] and j["errors"][0].get("fix_omitted") is True, j)

# ---- `fledge mcp` passes the fields on ----
put("m.fdg", "fn main() {\n" + unused + body + "}\n")
put("n.fdg", "fn main() {\n\tlet n = 1\n" + '\tprint("n = {n}")\n' * 60 + "}\n")
ask = lambda **m: json.dumps({"jsonrpc": "2.0", **m}) + "\n"
talk = ask(id=1, method="initialize", params={"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}})
for k, (tool, file) in enumerate((("verify", "m.fdg"), ("verify", "c.fdg"), ("verify", "n.fdg"), ("fix", "m.fdg"), ("verify", "g.fdg"))):
    talk += ask(id=10 + k, method="tools/call", params={"name": tool, "arguments": {"path": file}})
code, out, err = run("mcp", text=talk)
got = {m["id"]: m for m in map(json.loads, out.splitlines()) if "id" in m}
said = [json.loads(got[10 + k]["result"]["content"][0]["text"]) for k in range(5)]
ok("mcp verify: the number of errors", said[0].get("errors_total") == 120 and said[1].get("errors_total") == 5000, out[:600], err)
ok("mcp verify: long lines and fixes", "source_from" in said[4]["errors"][0] and "fix_omitted" in said[4]["errors"][0], said[4])
ok("mcp verify: the number of warnings", said[2].get("warnings_total") == 60, said[2])
ok("mcp fix: errors that are left", said[3].get("errors_total") == 120, said[3])
# ---- and `fledge fix` applies the long one ----
j = json.loads(run("fix", "g.fdg")[1])
ok("fix applies it", j["ok"] and j["fixed"] == 1 and run("run", "g.fdg")[1].strip() == "2001", str(j)[:300])
sys.exit(bad != 0)
