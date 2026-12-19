// The http workload in Bun: THREADS processes (Bun.spawn) each running Bun.serve on the same port with
// reusePort. Usage: bun server.bun.js PORT
const port = Number(process.argv[2]);
if (process.env.HTTP_CHILD) {
  Bun.serve({
    port, hostname: "127.0.0.1", reusePort: true,
    fetch: () => new Response("Hello, World!", { headers: { "Content-Type": "text/plain" } }),
  });
} else {
  const kids = [];
  for (let i = 0; i < Number(process.env.THREADS ?? 28); i++)
    kids.push(Bun.spawn([process.execPath, import.meta.path, String(port)], { env: { ...process.env, HTTP_CHILD: "1" }, stdio: ["ignore", "inherit", "inherit"] }));
  const stop = () => { for (const k of kids) k.kill(); process.exit(0); };
  process.on("SIGTERM", stop);
  process.on("SIGINT", stop);
  await Promise.all(kids.map((k) => k.exited));
}
