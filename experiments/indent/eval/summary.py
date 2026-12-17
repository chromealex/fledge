#!/usr/bin/env python3
"""Collects runs/*/*/{result,rounds,agent}.json into results.json and prints markdown tables.
NODE_PATH must point at gpt-tokenizer (see ../tokens.cjs) for the token counts of the answers."""
import json, os, statistics, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from tasks import TASKS
rows, texts = [], {}
for t in TASKS:
    for v in ("braces", "indent"):
        d = os.path.join(HERE, "runs", t["id"], f"{v}-1")
        if not os.path.exists(os.path.join(d, "result.json")):
            continue
        res = json.load(open(os.path.join(d, "result.json")))
        rounds = json.load(open(os.path.join(d, "rounds.json")))
        ag = json.load(open(os.path.join(d, "agent.json")))
        out = "".join(open(os.path.join(d, "out", f)).read() for f in res["written"])
        inp = "".join(open(os.path.join(d, "in", f)).read() for f in sorted(os.listdir(os.path.join(d, "in"))) if f.endswith(".fdg"))
        texts[t["id"] + v + "out"] = out
        texts[t["id"] + v + "in"] = inp
        rows.append(dict(task=t["id"], kind=t["kind"], variant=v, first_compile=rounds[0]["compiles"],
                         first_pass=rounds[0]["passed"], passed=res["passed"], fix_rounds=len(rounds) - 1,
                         agent_tokens=sum(r["tokens"] for r in ag["rounds"]),
                         tool_uses=sum(r["tool_uses"] for r in ag["rounds"]),
                         seconds=round(sum(r["ms"] for r in ag["rounds"]) / 1000),
                         files=len(res["written"]), leaked_braces=res["leaked_braces"]))
cnt = json.loads(subprocess.run(["node", os.path.join(HERE, "..", "tokens.cjs")], input=json.dumps(texts),
                                capture_output=True, text=True, check=True).stdout)
for r in rows:
    r["answer_tokens"] = cnt[r["task"] + r["variant"] + "out"][0]
    r["code_tokens"] = cnt[r["task"] + r["variant"] + "in"][0]
json.dump(rows, open(os.path.join(HERE, "results.json"), "w"), indent=1)
print("| task | kind | braces: pass / agent tokens / answer tokens | indent: pass / agent tokens / answer tokens |")
print("|---|---|---|---|")
by = {(r["task"], r["variant"]): r for r in rows}
for t in TASKS:
    b, i = by.get((t["id"], "braces")), by.get((t["id"], "indent"))
    if not b or not i: continue
    f = lambda r: f"{'yes' if r['first_pass'] else ('fixed' if r['passed'] else 'no')} / {r['agent_tokens']} / {r['answer_tokens']}"
    print(f"| {t['id']} | {t['kind']} | {f(b)} | {f(i)} |")
for v in ("braces", "indent"):
    rs = [r for r in rows if r["variant"] == v]
    print(v, "n", len(rs), "first compile", sum(r["first_compile"] for r in rs), "first pass", sum(r["first_pass"] for r in rs),
          "pass", sum(r["passed"] for r in rs), "agent tokens", sum(r["agent_tokens"] for r in rs),
          "median", statistics.median(r["agent_tokens"] for r in rs), "answer tokens", sum(r["answer_tokens"] for r in rs),
          "code tokens", rs[0]["code_tokens"], "tool uses", sum(r["tool_uses"] for r in rs), "s", sum(r["seconds"] for r in rs))
d = [by[(t["id"], "indent")]["agent_tokens"] - by[(t["id"], "braces")]["agent_tokens"] for t in TASKS]
print("indent - braces agent tokens per task: median", statistics.median(d), "min", min(d), "max", max(d), "indent cheaper in", sum(x < 0 for x in d), "of", len(d))
a = [100 * (by[(t["id"], "braces")]["answer_tokens"] - by[(t["id"], "indent")]["answer_tokens"]) / by[(t["id"], "braces")]["answer_tokens"] for t in TASKS]
print("answer token saving %%: median %.1f min %.1f max %.1f" % (statistics.median(a), min(a), max(a)))
