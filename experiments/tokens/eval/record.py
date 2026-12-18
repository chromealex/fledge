#!/usr/bin/env python3
"""record.py TASK VARIANT RUN AGENT_ID TOKENS TOOL_USES MS: usage of one agent round (from the Agent result)."""
import json, os, sys
t, v, r, aid, tok, tu, ms = sys.argv[1:8]
p = os.path.join(os.path.dirname(os.path.abspath(__file__)), "runs", t, f"{v}-{r}", "agent.json")
a = json.load(open(p)) if os.path.exists(p) else {"agent": aid, "rounds": []}
a["rounds"].append({"tokens": int(tok), "tool_uses": int(tu), "ms": int(ms)})
json.dump(a, open(p, "w"))
