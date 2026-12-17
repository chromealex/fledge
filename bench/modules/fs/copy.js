// Copies a tree of 20,000 files, counts the copies, and removes them.
const fs = require("fs");

const to = process.argv[2] + "/copy";
fs.cpSync(process.argv[2] + "/tree", to, { recursive: true });
console.log(fs.readdirSync(to, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).length);
fs.rmSync(to, { recursive: true });
