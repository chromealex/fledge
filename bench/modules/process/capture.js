// Runs `cat` on a 20 MB file 10 times and keeps its output (child_process); prints the total length.
const { spawnSync } = require("child_process");

let total = 0;
for (let i = 0; i < 10; i++) total += spawnSync("cat", [process.argv[2] + "/big.txt"], { maxBuffer: 1 << 30 }).stdout.length;
console.log(total);
