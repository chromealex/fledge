#!/usr/bin/env python3
"""Agent test of operators and interfaces.
  python3 run.py prepare DIR    make DIR/<task>/ with SPEC.md, spec/*.md and TASK.md for a fresh agent
  python3 run.py check DIR      check DIR/<task>/main.fdg: compiles? output right? tokens? -> results.json
Tokens are o200k (gpt-tokenizer; NODE_PATH must reach it)."""
import json, os, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from tasks import TASKS

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
FLEDGE = os.path.join(ROOT, "target", "release", "fledge")
SPECS = ["SPEC.md", "spec/interfaces.md", "spec/generics.md"]

def tokens(text):
    js = "let e=require('gpt-tokenizer/encoding/o200k_base').encode;let s=require('fs').readFileSync(0,'utf8');console.log(e(s).length)"
    r = subprocess.run(["node", "-e", js], input=text, capture_output=True, text=True)
    return int(r.stdout) if r.returncode == 0 else None

def prepare(d):
    for name, (task, out) in TASKS.items():
        t = os.path.join(d, name)
        os.makedirs(os.path.join(t, "spec"), exist_ok=True)
        for s in SPECS:
            shutil.copy(os.path.join(ROOT, s), os.path.join(t, s))
        with open(os.path.join(t, "TASK.md"), "w") as f:
            f.write(f"# Task\n\n{task}\n\nThe exact output of `fledge run main.fdg` must be:\n\n```\n{out}```\n\n"
                    "Write the whole program to main.fdg in this folder. Fledge is described in SPEC.md and the files in spec/.\n")

def check(d):
    res = {}
    for name, (task, out) in TASKS.items():
        f = os.path.join(d, name, "main.fdg")
        if not os.path.exists(f):
            res[name] = {"missing": True}
            continue
        c = subprocess.run([FLEDGE, "check", f], capture_output=True, text=True)
        r = subprocess.run([FLEDGE, "run", f], capture_output=True, text=True, timeout=60)
        src = open(f).read()
        res[name] = {"compiles": c.returncode == 0, "errors": [e.get("message") for e in json.loads(c.stdout or "{}").get("errors", [])][:5] if c.returncode else [],
                     "right": r.returncode == 0 and r.stdout == out, "output": r.stdout[:400], "tokens": tokens(src), "lines": src.count("\n")}
    json.dump(res, open(os.path.join(d, "results.json"), "w"), indent=1)
    for k, v in res.items():
        print(k, v.get("compiles"), v.get("right"), v.get("tokens"), v.get("errors"))

if __name__ == "__main__":
    {"prepare": prepare, "check": check}[sys.argv[1]](sys.argv[2])
