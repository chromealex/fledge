// Shuffles 10 million numbers five times and picks from them; prints the sum, which shuffling keeps.
const n = 10000000;
const items = new Int32Array(n).map((_, i) => i);
for (let k = 0; k < 5; k++) {
    for (let i = n - 1; i > 0; i--) {
        const j = Math.floor(Math.random() * (i + 1));
        const t = items[i];
        items[i] = items[j];
        items[j] = t;
    }
}
let picked = 0;
for (let k = 0; k < 1000000; k++) {
    picked += items[Math.floor(Math.random() * n)];
}
let sum = 0;
for (const x of items) sum += x;
console.log(sum + "\n" + (picked > 0));
