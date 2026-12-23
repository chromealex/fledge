function justify(words: string[], width: number): string {
  const lines: string[][] = [[]];
  let size = 0;
  for (const w of words) {
    if (lines[lines.length - 1].length > 0 && size + 1 + w.length > width) {
      lines.push([]);
      size = 0;
    }
    const line = lines[lines.length - 1];
    size += w.length + (line.length > 0 ? 1 : 0);
    line.push(w);
  }
  return lines
    .map((l, i) => {
      if (i === lines.length - 1 || l.length === 1) return l.join(" ");
      const gaps = l.length - 1;
      const spaces = width - l.reduce((s, w) => s + w.length, 0);
      let s = "";
      for (let j = 0; j < gaps; j++) s += l[j] + " ".repeat(Math.floor(spaces / gaps) + (j < spaces % gaps ? 1 : 0));
      return s + l[gaps];
    })
    .join("\n");
}

const width = Number(Deno.args[0]);
const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
const paras: string[] = [];
let cur: string[] = [];
for (const line of text.split("\n")) {
  const ws = line.split(/[ \t\r]+/).filter((w) => w !== "");
  if (ws.length > 0) cur.push(...ws);
  else if (cur.length > 0) {
    paras.push(justify(cur, width));
    cur = [];
  }
}
if (cur.length > 0) paras.push(justify(cur, width));
if (paras.length > 0) console.log(paras.join("\n\n"));
