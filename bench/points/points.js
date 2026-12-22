// N points as four columns x, y, z, mass, moved K times; see points.fdg.
const n = process.argv.length > 2 ? parseInt(process.argv[2]) : 1000000;
const k = process.argv.length > 3 ? parseInt(process.argv[3]) : 50;
const x = new Float64Array(n), y = new Float64Array(n), z = new Float64Array(n), m = new Float64Array(n);
let s = 42n;
const next = () => { s = (s * 1103515245n + 12345n) % 2147483648n; return Number(s); };
for (let i = 0; i < n; i++) {
  x[i] = (next() % 20000) / 100.0 - 100.0;
  y[i] = (next() % 20000) / 100.0 - 100.0;
  z[i] = (next() % 1000) / 100.0;
  m[i] = 1.0 + (i % 7);
}
let near = 0, sx = 0, sz = 0, sm = 0;
for (let step = 0; step < k; step++) {
  let sy = 0;
  sx = sz = sm = 0;
  for (let i = 0; i < n; i++) {
    const x2 = x[i] + 0.01 * y[i], y2 = y[i] - 0.01 * x[i], z2 = z[i] * 0.999 + 0.01;
    x[i] = x2; y[i] = y2; z[i] = z2;
    sx += x2 * m[i]; sy += y2 * m[i]; sz += z2 * m[i]; sm += m[i];
  }
  const cx = sx / sm, cy = sy / sm, cz = sz / sm;
  for (let i = 0; i < n; i++) {
    const dx = x[i] - cx, dy = y[i] - cy, dz = z[i] - cz;
    if (dx * dx + dy * dy + dz * dz < 2500.0) near++;
  }
}
console.log(`${near} ${Math.trunc(sx / sm * 1e6)} ${Math.trunc(sz / sm * 1e6)}`);
