// Parses 100,000 command lines against 8 options (util.parseArgs); prints a checksum of what it found.
const { parseArgs } = require("util");

const options = {
  verbose: { type: "boolean", short: "v" },
  force: { type: "boolean", short: "f" },
  "dry-run": { type: "boolean", short: "n" },
  output: { type: "string", short: "o", default: "out.txt" },
  jobs: { type: "string", short: "j", default: "4" },
  level: { type: "string", short: "l", default: "info" },
};
let sum = 0;
for (let i = 0; i < 100000; i++) {
  const args = ["-v", "--output", `o${i % 10}.txt`, "-j", String(i % 8), "in.txt"];
  if (i % 2 === 0) args.push("--force", "--level=debug", "extra.txt");
  const { values, positionals } = parseArgs({ args, options, allowPositionals: true });
  sum += values.output.length + Number(values.jobs) + values.level.length + positionals.length + (values.force ? 1 : 0) + (values.verbose ? 1 : 0);
}
console.log(sum);
