// Reads a .env file of 200,000 variables by hand (Node has no .env reader for a file's values); prints their number and the total length of the values.
const fs = require("fs");

const env = new Map();
for (let line of fs.readFileSync(process.argv[2] + "/app.env", "utf8").split("\n")) {
  line = line.trim();
  if (!line || line.startsWith("#")) continue;
  if (line.startsWith("export ")) line = line.slice(7);
  const eq = line.indexOf("=");
  const k = line.slice(0, eq).trim();
  let v = line.slice(eq + 1).trim();
  if (v.length >= 2 && (v[0] === '"' || v[0] === "'") && v[v.length - 1] === v[0]) v = v.slice(1, -1);
  env.set(k, v);
}
let total = 0;
for (const v of env.values()) total += v.length;
console.log(env.size, total);
