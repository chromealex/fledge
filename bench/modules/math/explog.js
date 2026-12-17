// Powers, logarithms and rounding over 5 million points.
const round = x => (x < 0 ? -Math.round(-x) : Math.round(x)); // halves away from zero, as C
let s = 0.0;
for (let i = 0; i < 5000000; i++) {
    const x = i * 0.000002;
    s += Math.pow(x, 1.5) + Math.exp(-x) + Math.log(x + 1.0) + Math.log2(x + 1.0) + Math.log10(x + 1.0) + round(x * 3.7) + Math.ceil(x) + Math.trunc(-x);
}
console.log(Math.trunc(s));
