// N round trips of a message of B bytes to an echo server in the same program (Bun.serve and WebSocket).
// Usage: bun echo.bun.js N B
const n = parseInt(process.argv[2]), msg = "x".repeat(parseInt(process.argv[3]));
const server = Bun.serve({ port: 0, fetch(req, s) { return s.upgrade(req) ? undefined : new Response("no", { status: 400 }); },
  websocket: { message(ws, m) { ws.send(m); } } });
const c = new WebSocket(`ws://127.0.0.1:${server.port}/`);
let i = 0, bytes = 0;
c.onopen = () => c.send(msg);
c.onmessage = (e) => {
  bytes += e.data.length;
  if (++i < n) c.send(msg);
  else { console.log(bytes); c.close(); server.stop(true); process.exit(0); }
};
