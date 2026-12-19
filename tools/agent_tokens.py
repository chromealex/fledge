#!/usr/bin/env python3
"""Tokens of the answers of `fledge context`, `query`, ... (spec/agents.md) against reading files or grep.

Usage: NODE_PATH=DIR/node_modules tools/agent_tokens.py [FLEDGE]   (DIR: where `npm install gpt-tokenizer` ran)
The program is bench/big/fdg (9 files, 2,900 lines). Counts with experiments/tokens/tok.cjs, o200k_base.
"whole files": all of each file that has the answer. "grep": `grep -rnw NAME`, and the definition itself, cut out by
hand; it misses nothing here but also shows other things of the same name.
"""
import json, os, re, subprocess, sys

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
fledge = os.path.realpath(sys.argv[1] if len(sys.argv) > 1 else f"{root}/target/release/fledge")
big = f"{root}/bench/big/fdg"
os.chdir(big)
env = {k: v for k, v in os.environ.items() if not k.endswith("_BASE_URL")}


def run(*a, stdin=""):
    return subprocess.run([fledge, *a], input=stdin, capture_output=True, text=True, env=env).stdout


def read(*names):
    return "".join(f"// {n}\n"+open(n).read() for n in names)


def having(word):
    return [f for f in sorted(os.listdir(".")) if f.endswith(".fdg") and re.search(rf"\b{word}\b", open(f).read())]


def grep(word, code=""):
    return subprocess.run(["grep", "-rnw", word, "."], capture_output=True, text=True).stdout+code


code = json.loads(run("context", "plan._binary"))["code"]
diff = "--- a/plan.fdg\n+++ b/plan.fdg\n@@ -220 +220 @@\n-x\n+y\n"
everything = read(*sorted(f for f in os.listdir(".") if f.endswith(".fdg")))
rows = [
    ("understand `plan._binary`", ["context", "plan._binary"], read(*having("_binary")), grep("_binary", code)),
    ("headers of exec.fdg", ["context", "exec.fdg"], read("exec.fdg"), None),
    ("uses of `table.Db`", ["query", "uses", "table.Db"], read(*having("Db")), grep("Db")),
    ("callers of `plan.bind`", ["query", "callers", "plan.bind"], read(*having("bind")), grep("bind")),
    ("tests that reach `plan.bind`", ["query", "tests", "plan.bind"], everything, None),
    ("API of table.fdg", ["api", "table.fdg"], read("table.fdg"), None),
    ("API of `json`", ["api", "json"], run("spec", "json"), None),
    ("what a diff of one line reaches", ["impact", "-"], everything, None),
    ("is everything fine", ["verify"], None, None),
    ("one section of a page (`tools`, fmt)", ["spec", "--json", "tools", "fmt"], run("spec", "tools"), None),
]
texts = {}
for i, (_, args, whole, g) in enumerate(rows):
    texts[f"{i}a"] = run(*args, stdin=diff)
    if whole is not None:
        texts[f"{i}b"] = whole
    if g is not None:
        texts[f"{i}c"] = g
ask = '{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n{"jsonrpc":"2.0","id":2,"method":"initialize"}\n'
lists = [json.loads(l)["result"] for l in run("mcp", stdin=ask).splitlines()]
# what a model gets: name, description and arguments of each tool, and the instructions
texts["mcp"] = json.dumps([{k: t[k] for k in ("name", "description", "inputSchema")} for t in lists[0]["tools"]], separators=(",", ":"))+lists[1]["instructions"]
n = json.loads(subprocess.run(["node", f"{root}/experiments/tokens/tok.cjs", "--count"], input=json.dumps(texts), capture_output=True, text=True, check=True).stdout)
t = lambda k: f"{n[k][0]:,}" if k in n else "–"
print("| question | command | answer | whole files | grep |\n|---|---|---:|---:|---:|")
for i, (what, args, _, _) in enumerate(rows):
    print(f"| {what} | `{' '.join(args)}` | {t(f'{i}a')} | {t(f'{i}b')} | {t(f'{i}c')} |")
print(f"\nTool list and instructions of `fledge mcp`, once per session: {t('mcp')} tokens.")
