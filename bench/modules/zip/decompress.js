// Reads a gzip file of a 32 MB log and counts the requests with status 404.
const fs = require("node:fs"), zlib = require("node:zlib");
const text = zlib.gunzipSync(fs.readFileSync(process.argv[2] + "/log.txt.gz")).toString("latin1");
console.log(text.length);
console.log(text.split('" 404 ').length - 1);
