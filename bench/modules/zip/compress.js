// gzip of a 32 MB log and back; prints the size and whether the text came back.
const fs = require("node:fs"), zlib = require("node:zlib");
const text = fs.readFileSync(process.argv[2] + "/log.txt");
const back = zlib.gunzipSync(zlib.gzipSync(text, { level: 6 }));
console.log(back.length);
console.log(back.equals(text) ? "true" : "false");
