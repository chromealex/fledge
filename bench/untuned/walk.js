// See walk.fdg.
const text = require("node:fs").readFileSync(process.argv[2], "utf8");
function walk(v, n) {
    if (v === null) n[5]++;
    else if (Array.isArray(v)) {
        n[1]++;
        for (const x of v) walk(x, n);
    } else if (typeof v === "object") {
        n[0]++;
        for (const k of Object.keys(v)) {
            n[6] += Buffer.byteLength(k);
            walk(v[k], n);
        }
    } else if (typeof v === "string") {
        n[2]++;
        n[6] += Buffer.byteLength(v);
    } else if (typeof v === "number") n[3]++;
    else n[4]++;
}
let n;
for (let i = 0; i < +process.argv[3]; i++) walk(JSON.parse(text), (n = [0, 0, 0, 0, 0, 0, 0]));
console.log(n.join(" "));
