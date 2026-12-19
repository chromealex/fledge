// The http workload in Node.js: node:cluster with THREADS worker processes running node:http (the primary
// hands out connections round-robin). Usage: node server.mjs PORT
import cluster from "node:cluster";
import http from "node:http";

if (cluster.isPrimary) {
  for (let i = 0; i < Number(process.env.THREADS ?? 28); i++) cluster.fork();
} else {
  http.createServer((req, res) => {
    res.writeHead(200, { "Content-Type": "text/plain" });
    res.end("Hello, World!");
  }).listen(Number(process.argv[2]), "127.0.0.1");
}
