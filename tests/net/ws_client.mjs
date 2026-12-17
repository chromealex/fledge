// tests/net.sh: Node's own WebSocket (Node 22+) against tests/net/ws_server.fdg. Usage: node ws_client.mjs PORT
const ws = new WebSocket(`ws://127.0.0.1:${process.argv[2]}/x`);
const got = [];
const big = "y".repeat(200000);
ws.onopen = () => { ws.send("hello"); ws.send("wörld"); ws.send(big); };
ws.onmessage = (e) => {
  got.push(e.data);
  if (got.length === 3) {
    const ok = got[0] === "HELLO" && got[1] === "WöRLD" && got[2] === big.toUpperCase();
    console.log(ok ? "ok" : "wrong: " + got.map((x) => x.slice(0, 20)).join(","));
    ws.close();
  }
};
ws.onclose = () => process.exit(0);
ws.onerror = (e) => { console.log("error " + e.message); process.exit(1); };
setTimeout(() => { console.log("timeout"); process.exit(1); }, 5000);
