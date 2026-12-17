// Upper and lower case of 16 MB of text in nine scripts; prints the lengths in bytes.
const text = require("fs").readFileSync(process.argv[2] + "/text.txt", "utf8");
console.log(Buffer.byteLength(text.toUpperCase()) + "\n" + Buffer.byteLength(text.toLowerCase()));
