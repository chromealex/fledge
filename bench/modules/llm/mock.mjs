// A local stand-in for the Anthropic Messages API, for the llm benchmarks (Node, so that the server is the same
// for every client): a fixed answer for each request, and for "stream": true a stream of N text deltas.
// Usage: node mock.mjs PORT N
import http from "node:http";

const [port, n] = process.argv.slice(2).map(Number);
const msg = JSON.stringify({
  id: "msg_01XFDUDYJgAACzvnptvVoYEL", type: "message", role: "assistant", model: "claude-opus-5-5",
  content: [
    { type: "thinking", thinking: "", signature: "EqQBCgIYAhIM1gbcDa9GJwZA2b3hGgxBdjrkzLoky3dl1pkiMOYds" },
    { type: "text", text: 'Hello! It is a pleasure to meet you. "Fledge" is a small language;\nhow can I help you today?' },
  ],
  stop_reason: "end_turn", stop_sequence: null, stop_details: null,
  usage: { input_tokens: 2095, cache_creation_input_tokens: 0, cache_read_input_tokens: 0, output_tokens: 503 },
});
const ev = (t, d) => `event: ${t}\ndata: ${JSON.stringify(d)}\n\n`;
const parts = [
  ev("message_start", { type: "message_start", message: { id: "msg_01", type: "message", role: "assistant", model: "claude-opus-5-5", content: [], stop_reason: null, usage: { input_tokens: 25, output_tokens: 1 } } }),
  ev("content_block_start", { type: "content_block_start", index: 0, content_block: { type: "text", text: "" } }),
];
const delta = ev("content_block_delta", { type: "content_block_delta", index: 0, delta: { type: "text_delta", text: "token " } });
for (let i = 0; i < n; i++) {
  parts.push(delta);
  if (i % 1000 === 999) parts.push(ev("ping", { type: "ping" }));
}
parts.push(ev("content_block_stop", { type: "content_block_stop", index: 0 }));
parts.push(ev("message_delta", { type: "message_delta", delta: { stop_reason: "end_turn", stop_sequence: null }, usage: { output_tokens: n } }));
parts.push(ev("message_stop", { type: "message_stop" }));
const sse = Buffer.from(parts.join(""));
const one = Buffer.from(msg);

http.createServer((req, res) => {
  const chunks = [];
  req.on("data", (c) => chunks.push(c));
  req.on("end", () => {
    if (req.method !== "POST" || req.url !== "/v1/messages") {
      res.writeHead(404).end();
      return;
    }
    const body = JSON.parse(Buffer.concat(chunks).toString());
    if (body.stream) {
      res.writeHead(200, { "content-type": "text/event-stream", "content-length": sse.length }).end(sse);
    } else {
      res.writeHead(200, { "content-type": "application/json", "content-length": one.length }).end(one);
    }
  });
}).listen(port, "127.0.0.1");
