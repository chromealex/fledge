// Base64 of 32 MB and back; prints the length of the text and whether the bytes came back.
const fs = require("fs");
const data = fs.readFileSync(process.argv[2] + "/data.bin");
const text = data.toString("base64");
const back = Buffer.from(text, "base64");
console.log(text.length + "\n" + back.equals(data));
