// Logs 200,000 messages with a field to a file (Node has no logger: a line per write); prints the number of lines.
const fs = require("fs");

const path = process.argv[2] + "/text.log";
const fd = fs.openSync(path, "w");
const DEBUG = 0, INFO = 1;
function log(level, msg) {
  if (level < INFO) return;
  fs.writeSync(fd, `${new Date().toISOString()} ${["DEBUG", "INFO "][level]} ${msg}\n`);
}
for (let i = 0; i < 200000; i++) {
  if (i % 4 === 0) log(DEBUG, `skipped ${i}`);
  else log(INFO, `request done n=${i}`);
}
fs.closeSync(fd);
console.log(fs.readFileSync(path, "utf8").split("\n").length - 1);
