// 50 million dice of 1 to 100; prints ten times their mean. Math.random cannot be seeded.
const n = 50000000;
let sum = 0;
for (let i = 0; i < n; i++) {
    sum += 1 + Math.floor(Math.random() * 100);
}
console.log(Math.floor((sum * 10 + n / 2) / n));
