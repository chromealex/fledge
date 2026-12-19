#!/usr/bin/env python3
"""Tokens (o200k_base) of Rosetta Code solutions: the Fledge programs in fdg/ against every solution that Rosetta
Code shows for the same task in Python, Rust, Go, C, JavaScript and Lua (the wikitext of each task page,
downloaded to upstream/ by fetch.sh). Blank lines and whole-line comments are not counted, in any language.
Usage: TOKENIZER_DIR=dir-with-node_modules/gpt-tokenizer python3 -I tokens.py   (writes results.json)"""
import json, os, re, statistics, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
LANGS = {"Python": ("python", "#"), "Rust": ("rust", "//"), "Go": ("go", "//"), "C": ("c", "//"),
         "JavaScript": ("javascript", "//"), "Lua": ("lua", "--")}


def clean(code, mark):
    code = re.sub(r"/\*.*?\*/", "", code, flags=re.S) if mark == "//" else code
    lines = [l.rstrip() for l in code.splitlines()]
    return "\n".join(l for l in lines if l.strip() and not l.strip().startswith(mark))


def blocks(wiki, lang, tag):
    m = re.search(r"^==\{\{header\|" + re.escape(lang) + r"\}\}==\s*$(.*?)(?=^==\{\{header\|)", wiki, re.S | re.M)
    if not m:
        return []
    return re.findall(r'<syntaxhighlight lang="?' + tag + r'"?[^>]*>(.*?)</syntaxhighlight>', m.group(1), re.S | re.I)


def count(texts):
    js = ("const {encode}=require(process.argv[1]+'/node_modules/gpt-tokenizer/cjs/encoding/o200k_base.js');"
          "const t=JSON.parse(require('fs').readFileSync(0,'utf8'));console.log(JSON.stringify(t.map(x=>encode(x).length)))")
    r = subprocess.run(["node", "-e", js, os.environ["TOKENIZER_DIR"]], input=json.dumps(texts), capture_output=True,
                       text=True, check=True)
    return json.loads(r.stdout)


def main():
    out = {}
    for f in sorted(os.listdir(os.path.join(HERE, "fdg"))):
        task = f[:-4]
        wiki = open(os.path.join(HERE, "upstream", task + ".wiki"), encoding="utf-8").read()
        row = {"Fledge": count([clean(open(os.path.join(HERE, "fdg", f)).read(), "//")])[0]}
        for lang, (tag, mark) in LANGS.items():
            codes = [clean(b, mark) for b in blocks(wiki, lang, tag)]
            codes = [c for c in codes if c]
            if codes:
                n = count(codes)
                row[lang] = {"min": min(n), "median": statistics.median(n), "solutions": len(n)}
        out[task] = row
        print(task, row)
    json.dump(out, open(os.path.join(HERE, "results.json"), "w"), indent=1)


if __name__ == "__main__":
    main()
