#!/usr/bin/env node
// Reads {"name": "text", ...} as JSON on stdin, prints {"name": [o200k, cl100k], ...}.
// Setup as in bench/tokens.cjs: npm install --no-save gpt-tokenizer (or set NODE_PATH).
const o200k = require("gpt-tokenizer/encoding/o200k_base").encode;
const cl100k = require("gpt-tokenizer/encoding/cl100k_base").encode;
const input = JSON.parse(require("fs").readFileSync(0, "utf8"));
const out = {};
for (const [k, v] of Object.entries(input)) out[k] = [o200k(v).length, cl100k(v).length];
console.log(JSON.stringify(out));
