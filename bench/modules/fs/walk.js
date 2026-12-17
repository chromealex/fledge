// Walks a tree of 20,000 files; prints their number and total size.
const fs = require("fs");
const path = require("path");

let n = 0, total = 0;
const root = process.argv[2] + "/tree";
for (const e of fs.readdirSync(root, { recursive: true, withFileTypes: true })) {
  if (e.isFile()) {
    n++;
    total += fs.statSync(path.join(e.parentPath, e.name)).size;
  }
}
console.log(n, total);
