class MinHeap {
  private a: string[] = [];
  get size(): number {
    return this.a.length;
  }
  push(x: string): void {
    const a = this.a;
    a.push(x);
    let i = a.length - 1;
    while (i > 0) {
      const p = (i - 1) >> 1;
      if (a[p] <= a[i]) break;
      [a[p], a[i]] = [a[i], a[p]];
      i = p;
    }
  }
  pop(): string {
    const a = this.a;
    const top = a[0];
    const last = a.pop()!;
    if (a.length > 0) {
      a[0] = last;
      let i = 0;
      for (;;) {
        const l = 2 * i + 1, r = l + 1;
        let m = i;
        if (l < a.length && a[l] < a[m]) m = l;
        if (r < a.length && a[r] < a[m]) m = r;
        if (m === i) break;
        [a[m], a[i]] = [a[i], a[m]];
        i = m;
      }
    }
    return top;
  }
}

const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
const deps = new Map<string, Set<string>>();
for (const line of text.split("\n")) {
  if (line.trim() === "") continue;
  const c = line.indexOf(":");
  const name = line.slice(0, c).trim();
  if (!deps.has(name)) deps.set(name, new Set());
  for (const d of line.slice(c + 1).trim().split(/\s+/)) {
    if (d === "") continue;
    if (!deps.has(d)) deps.set(d, new Set());
    deps.get(name)!.add(d);
  }
}
const users = new Map<string, string[]>();
const waiting = new Map<string, number>();
const ready = new MinHeap();
for (const [n, ds] of deps) {
  waiting.set(n, ds.size);
  for (const d of ds) {
    if (!users.has(d)) users.set(d, []);
    users.get(d)!.push(n);
  }
  if (ds.size === 0) ready.push(n);
}
const order: string[] = [];
while (ready.size > 0) {
  const n = ready.pop();
  order.push(n);
  for (const u of users.get(n) ?? []) {
    const c = waiting.get(u)! - 1;
    waiting.set(u, c);
    if (c === 0) ready.push(u);
  }
}
if (order.length !== deps.size) console.log("cycle");
else if (order.length > 0) console.log(order.join("\n"));
