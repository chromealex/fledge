#!/usr/bin/env python3
"""A model through the Claude Code command line, so a run uses the subscription it is logged in with.

    --model "python3 bench/ai/models/claude_cli.py [--model NAME] [--effort LEVEL]"

Each run of a task starts a new conversation in an empty folder outside the repository, with no tools
(`--tools ""`), no MCP servers, no settings or CLAUDE.md files, and the system prompt replaced by the runner's.
A repair continues the same conversation (`--resume`), so the model sees its earlier answers and the feedback.
Tokens and the cost at API prices come from Claude Code's JSON result.
"""
import argparse, json, os, subprocess, sys, tempfile, time

ap = argparse.ArgumentParser()
ap.add_argument("--model", default=None)
ap.add_argument("--effort", default=None)
ap.add_argument("--claude", default="claude")
opt = ap.parse_args()

req = json.load(sys.stdin)
state_dir = os.path.join(tempfile.gettempdir(), "fledge-ai-claude")
os.makedirs(state_dir, exist_ok=True)
if req.get("session"):
    sess = json.loads(req["session"])
    work = sess["dir"]
else:
    work = tempfile.mkdtemp(prefix="run-", dir=state_dir)
    sess = {"dir": work, "id": None}
cmd = [opt.claude, "-p", "--output-format", "json", "--tools", "", "--strict-mcp-config", "--setting-sources", "",
       "--system-prompt", req["system"]]
if opt.model:
    cmd += ["--model", opt.model]
if opt.effort:
    cmd += ["--effort", opt.effort]
if sess["id"]:
    cmd += ["--resume", sess["id"]]
env = {k: v for k, v in os.environ.items() if k not in ("ANTHROPIC_BASE_URL", "OPENAI_BASE_URL", "ANTHROPIC_API_KEY")}
t = time.time()
p = subprocess.run(cmd, input=req["messages"][-1]["content"], capture_output=True, text=True, cwd=work, env=env,
                   timeout=1800)
secs = time.time() - t
try:
    j = json.loads(p.stdout)
except json.JSONDecodeError:
    sys.exit(f"claude gave no JSON (exit {p.returncode}): {p.stdout[-1000:]} {p.stderr[-1000:]}")
if j.get("is_error"):
    sys.exit(f"claude failed: {j.get('result')}")
u = j.get("usage") or {}
sess["id"] = j.get("session_id")
print(json.dumps({"text": j.get("result") or "", "input_tokens": u.get("input_tokens", 0),
                  "output_tokens": u.get("output_tokens", 0), "cache_read_tokens": u.get("cache_read_input_tokens", 0),
                  "cache_write_tokens": u.get("cache_creation_input_tokens", 0), "cost_usd": j.get("total_cost_usd"),
                  "model": ",".join(j.get("modelUsage") or {}) or opt.model, "session": json.dumps(sess),
                  "seconds": secs, "turns": j.get("num_turns")}))
