// N tasks, due after 0 to 99 ms, with setTimeout; the program ends when all ran. Usage: node timers.js N
const n = parseInt(process.argv[2]);
let left = n;
for (let i = 0; i < n; i++) setTimeout(() => { if (--left === 0) console.log(n); }, i % 100);
