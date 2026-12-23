const n = parseInt(Deno.args[0]);
const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
const counts = new Map<string, number>();
for (const m of text.matchAll(/[A-Za-z]+/g)) {
  const w = m[0].toLowerCase();
  counts.set(w, (counts.get(w) ?? 0) + 1);
}
const es = [...counts.entries()].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
console.log(es.slice(0, n).map(([w, c]) => `${w} ${c}`).join("\n"));
