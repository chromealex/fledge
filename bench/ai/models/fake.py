#!/usr/bin/env python3
"""A model for testing the runner without calls: answers with the reference solution of the task.

FAKE_BREAK=1: the first answer has a broken line, so that the runner's repairs are exercised.
Tokens are characters / 4.
"""
import json, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import run  # noqa: E402

req = json.load(sys.stdin)
task = run.load_tasks([req["task"]])[0]
code = task.source("ref", req["lang"])
if os.environ.get("FAKE_BREAK") and req["attempt"] == 0:
    code = "this line does not compile\n" + code
text = f"```{run.LANGS[req['lang']]['fence']}\n{code}```\n"
prompt = len(req["system"]) + sum(len(m["content"]) for m in req["messages"])
print(json.dumps({"text": text, "input_tokens": prompt // 4, "output_tokens": len(text) // 4, "cache_read_tokens": 0,
                  "cache_write_tokens": 0, "cost_usd": None, "model": "fake", "session": None}))
