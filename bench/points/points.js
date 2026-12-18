// N points {x, y, z, mass} in an array, moved K times; see points.fdg.
const moved = (p, dt) => ({ x: p.x + dt * p.y, y: p.y - dt * p.x, z: p.z * 0.999 + dt, mass: p.mass });
const weighted = (p) => ({ x: p.x * p.mass, y: p.y * p.mass, z: p.z * p.mass, mass: p.mass });
const add = (a, b) => ({ x: a.x + b.x, y: a.y + b.y, z: a.z + b.z, mass: a.mass + b.mass });
function dist2(a, b) {
  const dx = a.x - b.x, dy = a.y - b.y, dz = a.z - b.z;
  return dx * dx + dy * dy + dz * dz;
}
const n = process.argv.length > 2 ? parseInt(process.argv[2]) : 1000000;
const k = process.argv.length > 3 ? parseInt(process.argv[3]) : 50;
const pts = [];
let s = 42n;
const next = () => { s = (s * 1103515245n + 12345n) % 2147483648n; return Number(s); };
for (let i = 0; i < n; i++) {
  const x = (next() % 20000) / 100.0 - 100.0;
  const y = (next() % 20000) / 100.0 - 100.0;
  pts.push({ x, y, z: (next() % 1000) / 100.0, mass: 1.0 + (i % 7) });
}
let near = 0;
let total = { x: 0, y: 0, z: 0, mass: 0 };
for (let step = 0; step < k; step++) {
  total = { x: 0, y: 0, z: 0, mass: 0 };
  for (let i = 0; i < n; i++) {
    const p = moved(pts[i], 0.01);
    pts[i] = p;
    total = add(total, weighted(p));
  }
  const c = { x: total.x / total.mass, y: total.y / total.mass, z: total.z / total.mass, mass: total.mass };
  for (const p of pts) if (dist2(p, c) < 2500.0) near++;
}
console.log(`${near} ${Math.trunc(total.x / total.mass * 1e6)} ${Math.trunc(total.z / total.mass * 1e6)}`);
