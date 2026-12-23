#!/usr/bin/env python3
"""A model whose answers are put into a folder by hand, or by another agent (the trial with Claude Code subagents).

AI_MAILBOX=DIR. For a request of task T, language L and attempt N the answer is DIR/answers/T-L-N.json:
{"text": ..., "usage": {"in", "out", "cr", "cw"}} (or, without usage, "total_tokens"), optional "seconds". When it is not there yet, the message to send is written to
DIR/pending/T-L-N.md (for attempt 0 the system prompt and the first prompt; later only the feedback), and the program
fails, so that the runner stops; running it again replays the answers that exist.
total_tokens is what the agent reported for that answer: input and output together, so the output is estimated as
characters / 4 and the rest is counted as input.
"""
import json, os, sys

box = os.environ["AI_MAILBOX"]
req = json.load(sys.stdin)
key = f"{req['task']}-{req['lang']}-{req['attempt']}"
ans = os.path.join(box, "answers", key + ".json")
if not os.path.exists(ans):
    os.makedirs(os.path.join(box, "pending"), exist_ok=True)
    last = req["messages"][-1]["content"]
    msg = (req["system"] + "\n\n---\n\n" + last) if req["attempt"] == 0 else last
    open(os.path.join(box, "pending", key + ".md"), "w").write(msg)
    print(f"no answer yet: {key}", file=sys.stderr)
    sys.exit(3)
a = json.load(open(ans))
u = a.get("usage")
if u:                                                      # exact counts, as the agent's transcript gives them
    t = {"input_tokens": u["in"], "output_tokens": u["out"], "cache_read_tokens": u["cr"], "cache_write_tokens": u["cw"]}
else:
    out = len(a["text"]) // 4
    t = {"input_tokens": max(0, a["total_tokens"] - out), "output_tokens": out, "cache_read_tokens": 0, "cache_write_tokens": 0}
print(json.dumps({"text": a["text"], **t, "cost_usd": None, "model": a.get("model", "subagent"),
                  "session": None, "seconds": a.get("seconds")}))
