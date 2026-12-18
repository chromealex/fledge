// Runs `echo` 1,000 times and keeps what it writes (child_process); prints the total length.
const { spawnSync } = require("child_process");

let total = 0;
for (let i = 0; i < 1000; i++) total += spawnSync("echo", ["run", String(i)]).stdout.length;
console.log(total);
