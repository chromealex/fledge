// See gz.fdg.
const fs = require("node:fs"), zlib = require("node:zlib");
const [mode, path, n] = process.argv.slice(2);
const data = fs.readFileSync(path);
if (mode === "save") fs.writeFileSync(n, zlib.gzipSync(data, { level: 6 }));
else {
    let out;
    for (let i = 0; i < +n; i++) out = mode === "pack" ? zlib.gzipSync(data, { level: 6 }) : zlib.gunzipSync(data);
    console.log(out.length);
}
