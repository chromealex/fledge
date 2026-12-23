type Tok = bigint | string;

class Bad extends Error {}

function tokens(line: string): Tok[] {
  const ts: Tok[] = [];
  let i = 0;
  while (i < line.length) {
    const c = line[i];
    if (c === " " || c === "\t") {
      i++;
    } else if (c >= "0" && c <= "9") {
      const s = i;
      while (i < line.length && line[i] >= "0" && line[i] <= "9") i++;
      if (i - s > 12) throw new Bad();
      ts.push(BigInt(line.slice(s, i)));
    } else if ("+-*/()".includes(c)) {
      ts.push(c);
      i++;
    } else {
      throw new Bad();
    }
  }
  return ts;
}

function evaluate(line: string): bigint {
  const ts = tokens(line);
  let pos = 0;
  const peek = (): Tok | undefined => ts[pos];
  const expr = (): bigint => {
    let v = term();
    while (peek() === "+" || peek() === "-") {
      const op = ts[pos++];
      const w = term();
      v = op === "+" ? v + w : v - w;
    }
    return v;
  };
  const term = (): bigint => {
    let v = unary();
    while (peek() === "*" || peek() === "/") {
      const op = ts[pos++];
      const w = unary();
      if (op === "*") v = v * w;
      else if (w === 0n) throw new Bad();
      else v = v / w; // bigint division rounds towards zero
    }
    return v;
  };
  const unary = (): bigint => {
    const t = peek();
    if (t === "-") {
      pos++;
      return -unary();
    }
    if (t === "(") {
      pos++;
      const v = expr();
      if (peek() !== ")") throw new Bad();
      pos++;
      return v;
    }
    if (typeof t === "bigint") {
      pos++;
      return t;
    }
    throw new Bad();
  };
  const v = expr();
  if (pos !== ts.length) throw new Bad();
  return v;
}

const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
const out: string[] = [];
for (const line of text.split("\n")) {
  if (line.replace(/[ \t]/g, "") === "") continue;
  try {
    out.push(evaluate(line).toString());
  } catch (e) {
    if (!(e instanceof Bad)) throw e;
    out.push("error");
  }
}
if (out.length) console.log(out.join("\n"));
