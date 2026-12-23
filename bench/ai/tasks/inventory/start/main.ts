const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
const stock = new Map<string, number>();
const out: string[] = [];
for (const line of text.split("\n")) {
  const parts = line.trim().split(/\s+/).filter((p) => p !== "");
  if (parts.length === 0) continue;
  const [cmd, item] = parts;
  const n = Number(parts[2]);
  if (cmd === "add") {
    stock.set(item, (stock.get(item) ?? 0) + n);
  } else if (cmd === "remove") {
    const have = stock.get(item) ?? 0;
    if (have < n) out.push(`error: not enough ${item}`);
    else stock.set(item, have - n);
  }
}
for (const item of [...stock.keys()].sort()) {
  const n = stock.get(item)!;
  if (n > 0) out.push(`${item} ${n}`);
}
if (out.length > 0) console.log(out.join("\n"));
