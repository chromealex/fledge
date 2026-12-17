// Parses a million times with offsets; prints the sum of their seconds.
const fs = require("fs");
let sum = 0;
for (const line of fs.readFileSync(process.argv[2] + "/times.txt", "utf8").trimEnd().split("\n")) {
    sum += Date.parse(line.slice(0, 22) + ":" + line.slice(22)) / 1000; // ISO 8601 wants +05:30
}
console.log(sum);
