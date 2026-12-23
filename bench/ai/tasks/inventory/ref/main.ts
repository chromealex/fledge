const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
const stock = new Map<string, number>();
const done: [string, number][] = [];
const out: string[] = [];
for (const line of text.split("\n")) {
  const parts = line.trim().split(/\s+/).filter((p) => p !== "");
  if (parts.length === 0) continue;
  if (parts[0] === "report") {
    const left = [...stock.values()].filter((n) => n > 0);
    out.push(`report: ${left.length} items, ${left.reduce((s, n) => s + n, 0)} units`);
    continue;
  }
  if (parts[0] === "undo") {
    const c = done.pop();
    if (c === undefined) out.push("error: nothing to undo");
    else stock.set(c[0], stock.get(c[0])! - c[1]);
    continue;
  }
  const [cmd, item] = parts;
  const n = Number(parts[2]);
  if (cmd === "add") {
    stock.set(item, (stock.get(item) ?? 0) + n);
    done.push([item, n]);
  } else if (cmd === "remove") {
    const have = stock.get(item) ?? 0;
    if (have < n) out.push(`error: not enough ${item}`);
    else {
      stock.set(item, have - n);
      done.push([item, -n]);
    }
  }
}
for (const item of [...stock.keys()].sort()) {
  const n = stock.get(item)!;
  if (n > 0) out.push(`${item} ${n}`);
}
if (out.length > 0) console.log(out.join("\n"));
