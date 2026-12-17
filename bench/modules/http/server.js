// The benchmark server in Node (one thread). Usage: node server.js PORT
const http = require("http");
const big = Buffer.alloc(64 << 20, 120); // /big: 64 MB for the download benchmark
http.createServer((req, res) => {
  const u = new URL(req.url, "http://x");
  if (u.pathname === "/big") {
    res.writeHead(200, { "content-type": "application/octet-stream", "content-length": big.length });
    res.end(big);
    return;
  }
  if (u.pathname === "/items") {
    const n = parseInt(u.searchParams.get("n") ?? "10") || 10;
    const items = [];
    for (let i = 0; i < n; i++) items.push({ id: i, name: `item ${i}`, price: i * 1.5, tags: ["a", "b"] });
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify(items));
    return;
  }
  res.writeHead(200, { "content-type": "text/plain" });
  res.end("Hello, World!");
}).listen(parseInt(process.argv[2]));
