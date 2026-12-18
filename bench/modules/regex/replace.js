const text = require("fs").readFileSync(process.argv[2] + "/log.txt", "utf8");
console.log(text.replace(/\w+@example\.com/g, "<email>").length);
