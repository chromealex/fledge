// The benchmark server in Bun (Bun.serve, one thread). Usage: bun server.bun.js PORT
Bun.serve({
  port: parseInt(process.argv[2]),
  fetch(req) {
    const u = new URL(req.url);
    if (u.pathname === "/items") {
      const n = parseInt(u.searchParams.get("n") ?? "10") || 10;
      const items = [];
      for (let i = 0; i < n; i++) items.push({ id: i, name: `item ${i}`, price: i * 1.5, tags: ["a", "b"] });
      return Response.json(items);
    }
    return new Response("Hello, World!");
  },
});
