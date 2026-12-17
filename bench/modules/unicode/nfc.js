// NFC of 16 MB of decomposed text; prints the length in bytes.
const text = require("fs").readFileSync(process.argv[2] + "/nfd.txt", "utf8");
console.log(Buffer.byteLength(text.normalize("NFC")));
