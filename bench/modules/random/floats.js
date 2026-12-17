// 50 million floats from 0 to 1; prints a hundred times their mean.
const n = 50000000;
let sum = 0.0;
for (let i = 0; i < n; i++) {
    sum += Math.random();
}
console.log(Math.trunc(sum / n * 100.0 + 0.5));
