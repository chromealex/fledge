// Writes 4 million u32 (little endian) and f64 (big endian) numbers as bytes, then reads them back.
const n = 4000000;
const data = Buffer.alloc(n * 12);
for (let i = 0; i < n; i++) {
    data.writeUInt32LE(Math.imul(i, 2654435761 | 0) >>> 0, i * 12);
    data.writeDoubleBE(i * 0.5, i * 12 + 4);
}
let ints = 0;
let floats = 0.0;
for (let k = 0; k < n; k++) {
    ints += data.readUInt32LE(k * 12);
    floats += data.readDoubleBE(k * 12 + 4);
}
console.log(data.length + "\n" + ints + "\n" + Math.trunc(floats));
