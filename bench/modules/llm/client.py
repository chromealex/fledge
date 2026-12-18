# The llm benchmark in Python: http.client (standard library; keeps the connection) and json.
# `client.py URL calls N` or `client.py URL stream`; prints the same sum as client.fdg.
import http.client, json, sys
from urllib.parse import urlparse

url, mode = sys.argv[1], sys.argv[2]
u = urlparse(url)
conn = http.client.HTTPConnection(u.hostname, u.port)
HEADERS = {"content-type": "application/json", "x-api-key": "bench", "anthropic-version": "2026-10-21"}

def request(prompt, stream):
    body = {"model": "claude-opus-5-5", "max_tokens": 16000, "messages": [{"role": "user", "content": prompt}]}
    if stream:
        body["stream"] = True
    conn.request("POST", "/v1/messages", json.dumps(body), HEADERS)
    r = conn.getresponse()
    if r.status != 200:
        sys.exit(f"status {r.status}")
    return r

if mode == "calls":
    total = 0
    for _ in range(int(sys.argv[3])):
        v = json.loads(request("Say hello.", False).read())
        text = "".join(b["text"] for b in v["content"] if b["type"] == "text")
        total += len(text.encode()) + v["usage"]["output_tokens"]
    print(total)
else:
    r = request("Write a long text.", True)
    parts, counted, out = [], 0, 0
    for line in r:
        if not line.startswith(b"data:"):
            continue
        v = json.loads(line[5:])
        t = v["type"]
        if t == "content_block_delta" and v["delta"]["type"] == "text_delta":
            parts.append(v["delta"]["text"])
            counted += len(v["delta"]["text"].encode())
        elif t == "message_delta":
            out = v["usage"]["output_tokens"]
        elif t == "error":
            sys.exit(v["error"]["message"])
    print(counted + len("".join(parts).encode()) + out)
