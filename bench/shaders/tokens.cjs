#!/usr/bin/env node
// Prints {"FILE": tokens} for the files given, without comments and blank lines, tokenizer o200k_base.
// Usage: npm install --no-save gpt-tokenizer && node bench/shaders/tokens.cjs FILE...
const fs = require("fs");
const { encode } = require("gpt-tokenizer/encoding/o200k_base");
const out = {};
for (const f of process.argv.slice(2)) {
  const text = fs.readFileSync(f, "utf8").replace(/\/\*[\s\S]*?\*\//g, "")
    .split("\n").map(l => l.replace(/\/\/.*$/, "").trimEnd()).filter(l => l.trim()).join("\n");
  out[f] = encode(text).length;
}
console.log(JSON.stringify(out));
