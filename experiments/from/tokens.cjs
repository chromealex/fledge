#!/usr/bin/env node
// Tokens (o200k_base) of each page spec/from/*.md.
// Usage: npm install --no-save gpt-tokenizer && node experiments/from/tokens.cjs
const fs = require("fs"), path = require("path");
const { encode } = require("gpt-tokenizer/encoding/o200k_base");
const dir = path.join(__dirname, "../../spec/from");
for (const f of fs.readdirSync(dir).filter(f => f.endsWith(".md")).sort()) {
  console.log(`${f}\t${encode(fs.readFileSync(path.join(dir, f), "utf8")).length}`);
}
