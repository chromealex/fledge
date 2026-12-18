#!/usr/bin/env python3
"""Collects runs/*/compact-1 into results.json and compares with the braces runs of experiments/indent
(results_exp_indent.json, same 20 tasks, same model, run the same way). NODE_PATH as for ../tok.cjs.
Also counts how often the answers use the new syntax in lines they added."""
import difflib, json, os, re, statistics, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(HERE))
import toks
from tasks import TASKS
import compact, run
base = {r["task"]: r for r in json.load(open(os.path.join(HERE, "results_exp_indent.json"))) if r["variant"] == "braces"}
rows, texts = [], {}
use = {"x++ / x--": 0, "field-init shorthand": 0, "grouped names": 0}
old_style = {"x += 1": 0}
for t in TASKS:
    d = os.path.join(HERE, "runs", t["id"], "compact-1")
    res = json.load(open(os.path.join(d, "result.json")))
    rounds = json.load(open(os.path.join(d, "rounds.json")))
    ag = json.load(open(os.path.join(d, "agent.json")))
    start = {k: compact.to_compact(v) for k, v in run.start_code(t).items()}
    out = ""
    for f in res["written"]:
        o = os.path.join(d, "out", f)
        new = open(o if os.path.exists(o) else o + ".txt").read()
        old = start.get(f, "")
        out += new
        added = [l[1:] for l in difflib.unified_diff(old.split("\n"), new.split("\n"), n=0, lineterm="") if l.startswith("+") and not l.startswith("+++")]
        for l in added:
            s = l.strip()
            use["x++ / x--"] += bool(re.search(r"(\+\+|--)$", s))
            old_style["x += 1"] += bool(re.search(r"[+-]= 1$", s))
            use["grouped names"] += bool(re.match(r"(fn \w+\(.*\b\w+, \w+: |\w+, \w+: )", s))
            use["field-init shorthand"] += bool(re.search(r"[A-Z]\w* \{[^}]*(\{ |, )\w+(,| \})", s))
    texts[t["id"]] = out
    rows.append(dict(task=t["id"], first_compile=rounds[0]["compiles"], first_pass=rounds[0]["passed"], passed=res["passed"],
                     agent_tokens=sum(r["tokens"] for r in ag["rounds"]), tool_uses=sum(r["tool_uses"] for r in ag["rounds"]),
                     seconds=round(sum(r["ms"] for r in ag["rounds"]) / 1000), files=len(res["written"])))
cnt = toks.count(texts)
for r in rows:
    r["answer_tokens"] = cnt[r["task"]][0]
import compact
inb = "".join(open(os.path.join(HERE, "corpus", f)).read() for f in sorted(os.listdir(os.path.join(HERE, "corpus"))))
inp = "".join(compact.to_compact(open(os.path.join(HERE, "corpus", f)).read()) for f in sorted(os.listdir(os.path.join(HERE, "corpus"))))
code = toks.count({"c": inp, "b": inb})
same = [r for r in rows if base[r["task"]]["files"] == r["files"]]
summ = {
    "first_compile": sum(r["first_compile"] for r in rows), "first_pass": sum(r["first_pass"] for r in rows),
    "braces_first_compile": sum(base[r["task"]]["first_compile"] for r in rows), "braces_first_pass": sum(base[r["task"]]["first_pass"] for r in rows),
    "code_tokens": code["c"][0], "braces_code_tokens": code["b"][0],
    "answer_tokens": sum(r["answer_tokens"] for r in rows), "braces_answer_tokens": sum(base[r["task"]]["answer_tokens"] for r in rows),
    "agent_tokens": sum(r["agent_tokens"] for r in rows), "braces_agent_tokens": sum(base[r["task"]]["agent_tokens"] for r in rows),
    "agent_median": statistics.median(r["agent_tokens"] for r in rows), "braces_agent_median": statistics.median(base[r["task"]]["agent_tokens"] for r in rows),
    "tool_uses": sum(r["tool_uses"] for r in rows), "braces_tool_uses": sum(base[r["task"]]["tool_uses"] for r in rows),
    "seconds": sum(r["seconds"] for r in rows), "braces_seconds": sum(base[r["task"]]["seconds"] for r in rows),
    "same_files_tasks": len(same), "same_files_answer": sum(r["answer_tokens"] for r in same), "same_files_braces_answer": sum(base[r["task"]]["answer_tokens"] for r in same),
    "uses_in_added_lines": use, "old_style_in_added_lines": old_style,
}
json.dump({"summary": summ, "rows": rows}, open(os.path.join(HERE, "results.json"), "w"), indent=1)
print(json.dumps(summ, indent=1))
for r in rows:
    print(r["task"], base[r["task"]]["agent_tokens"], r["agent_tokens"], base[r["task"]]["answer_tokens"], r["answer_tokens"])
