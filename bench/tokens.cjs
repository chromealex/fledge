#!/usr/bin/env node
// Counts the tokens of every benchmark program, without comments and blank lines.
// Agents pay for code in tokens, both when reading and when writing it.
//
// Usage: npm install --no-save gpt-tokenizer && node bench/tokens.cjs
//        node bench/tokens.cjs --save    also writes bench/tokens.json (every language of the ten programs, hello and
//                                        bench/parallel); python3 bench/charts.py makes tables and charts from it
// The tokenizer is o200k_base; other models split text a little differently.
const fs = require("fs"), path = require("path");
let encode;
try {
  encode = require("gpt-tokenizer/encoding/o200k_base").encode;
} catch {
  console.error("run first: npm install --no-save gpt-tokenizer");
  process.exit(2);
}

const langs = [["Fledge", "fdg"], ["Rust", "rs"], ["C", "c"], ["C++", "cpp"], ["Assembly", "asm"],
  ["C#", "cs"], ["Java", "java"], ["Kotlin", "kt"], ["Go", "go"], ["Swift", "swift"], ["Zig", "zig"], ["Zero", "0"]];

function clean(text, ext) {
  const mark = ext === "asm" ? ";" : ext === "py" || ext === "rb" ? "#" : ext === "lua" ? "--" : "//";
  if (ext !== "asm") text = text.replace(/\/\*[\s\S]*?\*\//g, "");
  return text.split("\n").map(line => {
    // a comment mark inside quotes is text
    let quote = null;
    for (let i = 0; i < line.length; i++) {
      const c = line[i];
      if (quote) { if (c === "\\") i++; else if (c === quote) quote = null; }
      else if (c === '"' || (c === "'" && line[i + 2] === "'") || (c === "'" && line[i + 1] === "\\")) quote = c;
      else if (line.startsWith(mark, i)) return line.slice(0, i).trimEnd();
    }
    return line.trimEnd();
  }).filter(line => line).join("\n");
}

// node bench/tokens.cjs FILE...: one line per file: name, tokens, lines (both without comments and blank lines)
// --raw: count the whole text, comments too (for compiler messages)
if (process.argv.length > 2 && process.argv[2] !== "--save") {
  const raw = process.argv[2] === "--raw";
  for (const file of process.argv.slice(raw ? 3 : 2)) {
    if (raw) { const t = fs.readFileSync(file, "utf8"); console.log(`${file} ${encode(t).length} ${t.split("\n").length}`); continue; }
    const ext = path.extname(file).slice(1);
    const text = clean(fs.readFileSync(file, "utf8"), ext === "toml" ? "asm" : ext);
    console.log(`${file} ${encode(text).length} ${text.split("\n").length}`);
  }
  process.exit(0);
}

// --save: {file: tokens} for the programs behind bench/summary.json
if (process.argv[2] === "--save") {
  const exts = [...langs.map(l => l[1]), "js", "php", "py", "rb", "lua"], files = [];
  for (const name of fs.readdirSync(__dirname).sort())
    if (name === "hello" || fs.existsSync(path.join(__dirname, name, name + ".js")))
      for (const ext of exts) files.push(`bench/${name}/${name}.${ext}`);
  const results = path.join(__dirname, "parallel", "results");
  for (const f of fs.readdirSync(results).sort()) {
    const r = JSON.parse(fs.readFileSync(path.join(results, f), "utf8"));
    if (!r.meta) continue;
    for (const table of ["compiled", "scripting"])
      for (const v of Object.values(r[table] || {})) if (v.src && v.src.startsWith("bench/parallel/")) files.push(v.src);
  }
  const out = {};
  for (const f of files) {
    const p = path.join(__dirname, "..", f);
    if (fs.existsSync(p)) out[f] = encode(clean(fs.readFileSync(p, "utf8"), path.extname(p).slice(1).replace("mjs", "js"))).length;
  }
  const lines = Object.keys(out).sort().map(f => `  ${JSON.stringify(f)}: ${out[f]}`);
  fs.writeFileSync(path.join(__dirname, "tokens.json"), `{\n "tokenizer": "o200k_base",\n "files": {\n${lines.join(",\n")}\n }\n}\n`);
  process.exit(0);
}

const rows = [], sum = langs.map(() => 0);
for (const name of fs.readdirSync(__dirname).sort()) {
  if (!fs.existsSync(path.join(__dirname, name, name + ".fdg"))) continue;
  rows.push([name, ...langs.map(([, ext]) => {
    const file = path.join(__dirname, name, `${name}.${ext}`);
    return fs.existsSync(file) ? encode(clean(fs.readFileSync(file, "utf8"), ext)).length : null;
  })]);
}
// languages without all programs get no total
langs.forEach((_, i) => { sum[i] = rows.every(r => r[i + 1] !== null) ? rows.reduce((s, r) => s + r[i + 1], 0) : null; });
const show = v => v === null ? "–" : String(v);
console.log(`| | ${langs.map(l => l[0]).join(" | ")} |\n|---|${"---:|".repeat(langs.length)}`);
for (const [name, ...v] of rows) console.log(`| ${name} | ${v.map(show).join(" | ")} |`);
console.log(`| **total** | ${sum.map(show).join(" | ")} |`);
