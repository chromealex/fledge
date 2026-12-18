// matmul of bench/matmul in f32 with Float32Array. Argument: n (default 800).
const n = process.argv[2] ? parseInt(process.argv[2]) : 800;
const a = new Float32Array(n * n), b = new Float32Array(n * n), c = new Float32Array(n * n);
for (let i = 0; i < n * n; i++) { a[i] = i % 7; b[i] = i % 5; }
for (let i = 0; i < n; i++)
    for (let k = 0; k < n; k++) {
        const x = a[i * n + k];
        for (let j = 0; j < n; j++) c[i * n + j] += Math.fround(x * b[k * n + j]);
    }
let sum = 0;
for (let i = 0; i < n * n; i++) sum += c[i];
console.log(Math.trunc(sum));
