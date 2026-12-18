#!/usr/bin/env node
// Reads {"name": "text", ...} as JSON on stdin.
// Prints {"name": {"o200k": [piece, ...], "cl100k": [piece, ...]}, ...}: the text split into its tokens.
// --count: prints {"name": [o200k, cl100k]} instead.
// Setup as in bench/tokens.cjs: npm install --no-save gpt-tokenizer (or set NODE_PATH).
const enc = {
  o200k: require("gpt-tokenizer/encoding/o200k_base"),
  cl100k: require("gpt-tokenizer/encoding/cl100k_base"),
};
const count = process.argv.includes("--count");
const input = JSON.parse(require("fs").readFileSync(0, "utf8"));
const out = {};
for (const [k, v] of Object.entries(input)) {
  if (count) { out[k] = [enc.o200k.encode(v).length, enc.cl100k.encode(v).length]; continue; }
  out[k] = {};
  for (const [name, e] of Object.entries(enc)) {
    const ids = e.encode(v);
    const pieces = ids.map(id => e.decode([id]));
    // a token that splits a UTF-8 character decodes to U+FFFD; fall back to decoding by prefixes
    if (pieces.join("") !== v) {
      const fixed = []; let prev = "";
      for (let i = 0; i < ids.length; i++) {
        const cur = e.decode(ids.slice(0, i + 1));
        fixed.push(cur.startsWith(prev) ? cur.slice(prev.length) : "");
        prev = cur;
      }
      out[k][name] = fixed;
    } else out[k][name] = pieces;
  }
}
process.stdout.write(JSON.stringify(out));
