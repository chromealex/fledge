#!/usr/bin/env python3
"""A local stand-in for the Anthropic Messages API and OpenAI-compatible chat completions, for tests/llm.sh.
It answers with responses of the documented shapes (JSON and server-sent events) and never calls a real service.
What it does depends on the last user text:
  echo           the text of the answer is the request body, with the anthropic-beta header as "_beta"
  rate limit     429 twice (retry-after: 0), then an answer; counted per request body
  overloaded     529 (Anthropic) / 503 (OpenAI) every time, retry-after: 0
  bad request    400 invalid_request_error
  stream error   an error event in the middle of a stream
  refuse         stop_reason refusal
  anything else  "Hi there" (with a summarized thinking block for Anthropic)
With tools in the request and no tool result yet, it asks for the first tool with {"city": "Paris"}; after a tool
result it answers "Result: <the result>". With a JSON schema it answers {"name": "Ann", "age": 31}.
Usage: mock.py PORT
"""
import json, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

KEY = "test-key"
counts, lock = {}, threading.Lock()


def last_user_text(msgs):
    for m in reversed(msgs):
        if m.get("role") != "user":
            continue
        c = m.get("content")
        if isinstance(c, str):
            return c, None
        for b in c:
            if b.get("type") == "tool_result":
                return "", b
            if b.get("type") == "text":
                return b["text"], None
    return "", None


def plan(body, raw, openai, beta=""):
    """(status, headers, kind, payload): kind is text, tool, json or error"""
    msgs = body.get("messages", [])
    text, result = last_user_text(msgs)
    if openai and msgs and msgs[-1].get("role") == "tool":
        result = {"content": msgs[-1].get("content", ""), "is_error": False}
    if text == "echo":
        return 200, {}, "text", json.dumps(dict(body, _beta=beta))
    if text == "rate limit":
        with lock:
            n = counts[raw] = counts.get(raw, 0) + 1
        if n % 3:
            return 429, {"retry-after": "0"}, "error", ("rate_limit_error", "Number of request tokens has exceeded your per-minute rate limit")
    if text == "overloaded":
        return (503 if openai else 529), {"retry-after": "0"}, "error", ("overloaded_error", "Overloaded")
    if text == "bad request":
        return 400, {}, "error", ("invalid_request_error", "messages: roles must alternate between \"user\" and \"assistant\"")
    if text == "refuse":
        return 200, {}, "refusal", ""
    if result is not None:
        content = result.get("content", "")
        if isinstance(content, list):
            content = "".join(b.get("text", "") for b in content)
        return 200, {}, "text", ("Tool error: " if result.get("is_error") else "Result: ") + content
    if body.get("tools"):
        t = body["tools"][0]
        return 200, {}, "tool", t["function"]["name"] if openai else t["name"]
    if body.get("output_config", {}).get("format") or body.get("response_format"):
        return 200, {}, "text", json.dumps({"name": "Ann", "age": 31})
    if text == "stream error":
        return 200, {}, "stream error", "Hi"
    if text == "two texts":
        return 200, {}, "two texts", ""
    return 200, {}, "text", "Hi there"


def chunks(s, n=3):
    return [s[i:i + n] for i in range(0, len(s), n)] or [""]


# ---------------- Anthropic ----------------
def anthropic_message(kind, payload, model):
    content, stop = [], "end_turn"
    if kind in ("text", "stream error"):
        content = [{"type": "thinking", "thinking": "The user greets me.", "signature": "sig-abc"},
                   {"type": "text", "text": payload}]
    elif kind == "tool":
        content = [{"type": "text", "text": "Let me check."},
                   {"type": "tool_use", "id": "toolu_01", "name": payload, "input": {"city": "Paris"}}]
        stop = "tool_use"
    elif kind == "refusal":
        stop = "refusal"
    elif kind == "two texts":
        content = [{"type": "text", "text": 'a "b\nd'}, {"type": "text", "text": "c"}]
    return {"id": "msg_01", "type": "message", "role": "assistant", "model": model, "content": content,
            "stop_reason": stop, "stop_sequence": None, "stop_details": None,
            "usage": {"input_tokens": 12, "output_tokens": 7, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0}}


def anthropic_sse(msg, kind):
    ev = []
    def send(t, d):
        ev.append(f"event: {t}\ndata: {json.dumps(d)}\n\n")
    start = dict(msg, content=[], stop_reason=None, usage=dict(msg["usage"], output_tokens=1))
    send("message_start", {"type": "message_start", "message": start})
    send("ping", {"type": "ping"})
    if kind == "two texts":  # two text blocks, with a delta of the first after the second has begun
        for i, t in ((0, 'a "b\n'), (1, "c"), (0, "d")):
            if t != "d":
                send("content_block_start", {"type": "content_block_start", "index": i, "content_block": {"type": "text", "text": ""}})
            send("content_block_delta", {"type": "content_block_delta", "index": i, "delta": {"type": "text_delta", "text": t}})
    for i, b in enumerate(msg["content"] if kind != "two texts" else []):
        if b["type"] == "text":
            send("content_block_start", {"type": "content_block_start", "index": i, "content_block": {"type": "text", "text": ""}})
            for c in chunks(b["text"]):
                send("content_block_delta", {"type": "content_block_delta", "index": i, "delta": {"type": "text_delta", "text": c}})
                if kind == "stream error":
                    send("error", {"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}})
                    return "".join(ev)
        elif b["type"] == "thinking":
            send("content_block_start", {"type": "content_block_start", "index": i, "content_block": {"type": "thinking", "thinking": "", "signature": ""}})
            for c in chunks(b["thinking"], 8):
                send("content_block_delta", {"type": "content_block_delta", "index": i, "delta": {"type": "thinking_delta", "thinking": c}})
            send("content_block_delta", {"type": "content_block_delta", "index": i, "delta": {"type": "signature_delta", "signature": b["signature"]}})
        elif b["type"] == "tool_use":
            send("content_block_start", {"type": "content_block_start", "index": i, "content_block": {"type": "tool_use", "id": b["id"], "name": b["name"], "input": {}}})
            for c in chunks(json.dumps(b["input"]), 5):
                send("content_block_delta", {"type": "content_block_delta", "index": i, "delta": {"type": "input_json_delta", "partial_json": c}})
        send("content_block_stop", {"type": "content_block_stop", "index": i})
    send("message_delta", {"type": "message_delta", "delta": {"stop_reason": msg["stop_reason"], "stop_sequence": None}, "usage": {"output_tokens": msg["usage"]["output_tokens"]}})
    send("message_stop", {"type": "message_stop"})
    return "".join(ev)


# ---------------- OpenAI ----------------
def openai_message(kind, payload, model):
    m, finish = {"role": "assistant", "content": None}, "stop"
    if kind in ("text", "stream error"):
        m["content"] = payload
    elif kind == "tool":
        m["tool_calls"] = [{"id": "call_01", "type": "function", "function": {"name": payload, "arguments": json.dumps({"city": "Paris"})}}]
        finish = "tool_calls"
    elif kind == "refusal":
        finish = "content_filter"
    return {"id": "chatcmpl-01", "object": "chat.completion", "created": 1700000000, "model": model,
            "choices": [{"index": 0, "message": m, "finish_reason": finish}],
            "usage": {"prompt_tokens": 12, "completion_tokens": 7, "total_tokens": 19}}


def openai_sse(msg, kind):
    ev, base = [], {"id": msg["id"], "object": "chat.completion.chunk", "created": msg["created"], "model": msg["model"]}
    def send(delta, finish=None):
        ev.append("data: " + json.dumps(dict(base, choices=[{"index": 0, "delta": delta, "finish_reason": finish}])) + "\n\n")
    m = msg["choices"][0]["message"]
    send({"role": "assistant", "content": ""})
    if m.get("content"):
        for c in chunks(m["content"]):
            send({"content": c})
            if kind == "stream error":
                ev.append("data: " + json.dumps({"error": {"message": "server overloaded", "type": "server_error"}}) + "\n\n")
                return "".join(ev)
    for i, t in enumerate(m.get("tool_calls", [])):
        send({"tool_calls": [{"index": i, "id": t["id"], "type": "function", "function": {"name": t["function"]["name"], "arguments": ""}}]})
        for c in chunks(t["function"]["arguments"], 4):
            send({"tool_calls": [{"index": i, "function": {"arguments": c}}]})
    send({}, msg["choices"][0]["finish_reason"])
    ev.append("data: " + json.dumps(dict(base, choices=[], usage=msg["usage"])) + "\n\n")
    ev.append("data: [DONE]\n\n")
    return "".join(ev)


class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def reply(self, status, body, ctype="application/json", headers={}):
        data = body.encode()
        self.send_response(status)
        self.send_header("content-type", ctype)
        self.send_header("content-length", str(len(data)))
        for k, v in headers.items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("content-length", 0)))
        openai = self.path.endswith("/chat/completions")
        if not openai and self.path != "/v1/messages":
            return self.reply(404, json.dumps({"type": "error", "error": {"type": "not_found_error", "message": "Not found"}}))
        if openai:
            auth = self.headers.get("authorization")
            if auth is not None and auth != "Bearer " + KEY:
                return self.reply(401, json.dumps({"error": {"message": "Incorrect API key provided", "type": "invalid_request_error", "code": "invalid_api_key"}}))
        else:
            if self.headers.get("x-api-key") != KEY:
                return self.reply(401, json.dumps({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}}))
            if not self.headers.get("anthropic-version"):
                return self.reply(400, json.dumps({"type": "error", "error": {"type": "invalid_request_error", "message": "anthropic-version: header is required"}}))
        try:
            body = json.loads(raw)
        except ValueError:
            return self.reply(400, json.dumps({"type": "error", "error": {"type": "invalid_request_error", "message": "There was an error parsing the body as JSON"}}))
        status, headers, kind, payload = plan(body, raw, openai, self.headers.get("anthropic-beta", ""))
        if kind == "error":
            t, m = payload
            e = {"error": {"message": m, "type": t, "code": None}} if openai else {"type": "error", "error": {"type": t, "message": m}, "request_id": "req_01"}
            return self.reply(status, json.dumps(e), headers=headers)
        model = body.get("model", "")
        msg = openai_message(kind, payload, model) if openai else anthropic_message(kind, payload, model)
        if body.get("stream"):
            return self.reply(200, openai_sse(msg, kind) if openai else anthropic_sse(msg, kind), "text/event-stream")
        self.reply(200, json.dumps(msg))


ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
