const text = require("fs").readFileSync(process.argv[2] + "/log.txt", "utf8");
let count = 0, total = 0;
for (const m of text.matchAll(/status=5\d\d took=(\d+)ms/g)) {
  count++;
  total += Number(m[1]);
}
console.log(count, total);
