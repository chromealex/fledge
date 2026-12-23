"""subagent_answer.py KEY AGENT_ID [--from N]: a Claude Code subagent's last answer and its token usage (from its transcript, since its N-th model call) into $AI_MAILBOX/answers/KEY.json, for models/mailbox.py"""
import json, os, sys
key, aid = sys.argv[1], sys.argv[2]
p = os.path.join(os.environ["AI_TRANSCRIPTS"], f"agent-{aid}.jsonl")   # Claude Code keeps subagent transcripts in <project>/<session>/subagents/
msgs = [json.loads(l) for l in open(p)]
asst = [j for j in msgs if j.get("type") == "assistant"]
start = int(sys.argv[4]) if len(sys.argv) > 4 else 0
use = {"in": 0, "cw": 0, "cr": 0, "out": 0}
text, tools, model = None, [], None
for j in asst[start:]:
    m = j["message"]; u = m.get("usage") or {}
    use["in"] += u.get("input_tokens", 0); use["cw"] += u.get("cache_creation_input_tokens", 0)
    use["cr"] += u.get("cache_read_input_tokens", 0); use["out"] += u.get("output_tokens", 0)
    model = m.get("model")
    for c in m["content"]:
        if c.get("type") == "tool_use":
            tools.append(c["name"])
            if c["name"] == "SubagentHandback":
                inp = c["input"]; text = inp.get("report") or inp.get("message") or inp.get("text") or json.dumps(inp)
        elif c.get("type") == "text" and c["text"].strip():
            text = c["text"]
os.makedirs(os.path.join(os.environ["AI_MAILBOX"], "answers"), exist_ok=True)
json.dump({"text": text, "total_tokens": sum(use.values()), "usage": use, "tools": tools, "model": model, "assistant_messages": len(asst)},
          open(os.path.join(os.environ["AI_MAILBOX"], "answers", key + ".json"), "w"), indent=1)
print(key, use, tools, len(asst), (text or "")[:60].replace("\n", " "))
