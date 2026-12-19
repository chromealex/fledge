#!/usr/bin/env python3
"""pass@1 of the completions in completions/<lang>.json on the sample (sample.json): each program is
prompt + completion (cut at the language's stop words) + tests, run once with a 30 s limit.
Fledge: fledge run; Python: python3; Rust: rustc -O (edition 2021), then the program; TypeScript: deno check
(strict type check, as MultiPL-E checks with tsc), then bun. Writes results.json and prints a summary.
Tokens: of the completions (o200k_base, gpt-tokenizer), if the tokenizer is installed in TOKENIZER_DIR."""
import json, os, re, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
LANGS = ["fdg", "py", "rs", "ts"]
NAMES = {"fdg": "Fledge", "py": "Python", "rs": "Rust", "ts": "TypeScript"}


def cut(body, stops):
    i = min([body.find(s) for s in stops if s in body] or [len(body)])
    return body[:i]


def program(lang, p, body):
    body = cut("\n" + body, p["stop"])[1:] if lang != "py" else cut(body, p["stop"])
    if not body.endswith("\n"):
        body += "\n"
    tests = p["tests"]
    if lang in ("ts",) and not tests.lstrip().startswith("}"):
        tests = "}\n\n" + tests
    return p["prompt"] + body + ("\n" if lang == "py" else "") + tests, body


def run(lang, src, d):
    f = os.path.join(d, "p." + lang)
    open(f, "w").write(src)
    try:
        if lang == "fdg":
            r = subprocess.run([FLEDGE, "run", f], capture_output=True, timeout=30)
        elif lang == "py":
            r = subprocess.run([sys.executable, "-I", f], capture_output=True, timeout=30)
        elif lang == "rs":
            r = subprocess.run(["rustc", "-O", "--edition", "2021", "-o", os.path.join(d, "p"), f], capture_output=True, timeout=120)
            if r.returncode == 0:
                r = subprocess.run([os.path.join(d, "p")], capture_output=True, timeout=30)
        else:
            r = subprocess.run(["deno", "check", "-q", f], capture_output=True, timeout=120,
                               env=dict(os.environ, DENO_NO_UPDATE_CHECK="1", NO_COLOR="1"))
            if r.returncode == 0:
                r = subprocess.run(["bun", f], capture_output=True, timeout=30)
    except subprocess.TimeoutExpired:
        return False, "timeout"
    return r.returncode == 0, (r.stdout + r.stderr).decode(errors="replace")[-600:]


def tokens(texts):
    d = os.environ.get("TOKENIZER_DIR")
    if not d:
        return None
    js = ("const {encode}=require(process.argv[1]+'/node_modules/gpt-tokenizer/cjs/encoding/o200k_base.js');"
          "const t=JSON.parse(require('fs').readFileSync(0,'utf8'));console.log(JSON.stringify(t.map(x=>encode(x).length)))")
    r = subprocess.run(["node", "-e", js, d], input=json.dumps(texts), capture_output=True, text=True, check=True)
    return json.loads(r.stdout)


def main():
    sample = json.load(open(os.path.join(HERE, "sample.json")))["problems"]
    out = {}
    for lang in LANGS:
        prompts = {x["name"]: x for x in json.load(open(os.path.join(HERE, "prompts", f"{lang}.json")))}
        comps = json.load(open(os.path.join(HERE, "completions", f"{lang}.json")))
        res, bodies = {}, []
        with tempfile.TemporaryDirectory() as d:
            for n in sample:
                src, body = program(lang, prompts[n], comps.get(n, ""))
                ok, log = run(lang, src, d)
                res[n] = {"pass": ok, "log": "" if ok else log}
                bodies.append(body)
        toks = tokens(bodies)
        if toks:
            for n, t in zip(sample, toks):
                res[n]["tokens"] = t
        out[lang] = res
        passed = sum(r["pass"] for r in res.values())
        print(NAMES[lang], f"pass@1 {passed}/{len(sample)}", f"tokens {sum(toks)}" if toks else "", flush=True)
    json.dump(out, open(os.path.join(HERE, "results.json"), "w"), indent=1, ensure_ascii=False)


if __name__ == "__main__":
    main()
