// The llm benchmark in JavaScript (Node and Bun): fetch and JSON.
// `client.mjs URL calls N` or `client.mjs URL stream`; prints the same sum as client.fdg.
const [url, mode, n] = process.argv.slice(2);
const headers = { "content-type": "application/json", "x-api-key": "bench", "anthropic-version": "2026-10-21" };

async function request(prompt, stream) {
  const body = { model: "claude-opus-5-5", max_tokens: 16000, messages: [{ role: "user", content: prompt }] };
  if (stream) body.stream = true;
  const r = await fetch(url + "/v1/messages", { method: "POST", headers, body: JSON.stringify(body) });
  if (!r.ok) throw new Error("status " + r.status);
  return r;
}

const bytes = (s) => Buffer.byteLength(s);
if (mode === "calls") {
  let total = 0;
  for (let i = 0; i < Number(n); i++) {
    const v = await (await request("Say hello.", false)).json();
    const text = v.content.filter((b) => b.type === "text").map((b) => b.text).join("");
    total += bytes(text) + v.usage.output_tokens;
  }
  console.log(total);
} else {
  const r = await request("Write a long text.", true);
  const dec = new TextDecoder();
  let rest = "", parts = [], counted = 0, out = 0;
  const line = (l) => {
    if (!l.startsWith("data:")) return;
    const v = JSON.parse(l.slice(5));
    if (v.type === "content_block_delta" && v.delta.type === "text_delta") {
      parts.push(v.delta.text);
      counted += bytes(v.delta.text);
    } else if (v.type === "message_delta") out = v.usage.output_tokens;
    else if (v.type === "error") throw new Error(v.error.message);
  };
  for await (const chunk of r.body) {
    const lines = (rest + dec.decode(chunk, { stream: true })).split("\n");
    rest = lines.pop();
    lines.forEach(line);
  }
  line(rest);
  console.log(counted + bytes(parts.join("")) + out);
}
