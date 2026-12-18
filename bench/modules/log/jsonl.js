// Logs 200,000 messages with a field to a file as JSON lines (Node has no logger: a line per write); prints the number of lines.
const fs = require("fs");

const path = process.argv[2] + "/json.log";
const fd = fs.openSync(path, "w");
for (let i = 0; i < 200000; i++) {
  fs.writeSync(fd, JSON.stringify({ time: new Date().toISOString(), level: "warn", msg: 'slow "request"', n: String(i) }) + "\n");
}
fs.closeSync(fd);
console.log(fs.readFileSync(path, "utf8").split("\n").length - 1);
