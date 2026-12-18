const text = require("fs").readFileSync(process.argv[2] + "/log.txt", "utf8");
console.log(text.match(/timeout|refused/gi).length);
