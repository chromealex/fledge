const text = require("fs").readFileSync(process.argv[2] + "/log.txt", "utf8");
console.log(text.match(/\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b/g).length);
