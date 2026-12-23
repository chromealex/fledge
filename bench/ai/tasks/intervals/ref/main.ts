const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
const ivs: [bigint, bigint][] = [];
for (const line of text.split("\n")) {
  const p = line.trim().split(/\s+/);
  if (p.length === 2) ivs.push([BigInt(p[0]), BigInt(p[1])]);
}
ivs.sort((x, y) => (x[0] < y[0] ? -1 : x[0] > y[0] ? 1 : x[1] < y[1] ? -1 : x[1] > y[1] ? 1 : 0));
const merged: [bigint, bigint][] = [];
for (const [a, b] of ivs) {
  const last = merged[merged.length - 1];
  if (last && a <= last[1]) {
    if (b > last[1]) last[1] = b;
  } else {
    merged.push([a, b]);
  }
}
const out = merged.map(([a, b]) => `${a} ${b}`);
out.push(`total ${merged.reduce((s, [a, b]) => s + (b - a), 0n)}`);
console.log(out.join("\n"));
