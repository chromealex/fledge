// Downloads a URL N times with fetch and prints the bytes. Usage: node download.js URL N
let total = 0;
for (let i = 0; i < parseInt(process.argv[3]); i++) total += (await (await fetch(process.argv[2])).arrayBuffer()).byteLength;
console.log(total);
