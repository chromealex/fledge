// vector workloads in JavaScript with a small Vec3 class and 4x4 arrays; see vec.fdg.
class V3 {
  constructor(x, y, z) { this.x = x; this.y = y; this.z = z; }
  add(b) { return new V3(this.x + b.x, this.y + b.y, this.z + b.z); }
  sub(b) { return new V3(this.x - b.x, this.y - b.y, this.z - b.z); }
  scale(s) { return new V3(this.x * s, this.y * s, this.z * s); }
  dot(b) { return this.x * b.x + this.y * b.y + this.z * b.z; }
  cross(b) { return new V3(this.y * b.z - this.z * b.y, this.z * b.x - this.x * b.z, this.x * b.y - this.y * b.x); }
  normalize() { const l = Math.sqrt(this.dot(this)); return l === 0 ? this : this.scale(1.0 / l); }
}
function matmul(a, b) {
  const r = new Array(16);
  for (let c = 0; c < 4; c++)
    for (let k = 0; k < 4; k++)
      r[c * 4 + k] = a[k] * b[c * 4] + a[4 + k] * b[c * 4 + 1] + a[8 + k] * b[c * 4 + 2] + a[12 + k] * b[c * 4 + 3];
  return r;
}
function rotation(x, y, z, w) {
  const x2 = x + x, y2 = y + y, z2 = z + z, xx = x * x2, xy = x * y2, xz = x * z2, yy = y * y2, yz = y * z2, zz = z * z2;
  const wx = w * x2, wy = w * y2, wz = w * z2;
  return [1 - (yy + zz), xy + wz, xz - wy, 0, xy - wz, 1 - (xx + zz), yz + wx, 0, xz + wy, yz - wx, 1 - (xx + yy), 0, 0, 0, 0, 1];
}
function lookAt(eye, target, up) {
  const f = target.sub(eye).normalize(), s = f.cross(up).normalize(), u = s.cross(f);
  return [s.x, u.x, -f.x, 0, s.y, u.y, -f.y, 0, s.z, u.z, -f.z, 0, -s.dot(eye), -u.dot(eye), f.dot(eye), 1];
}
function particles(n, steps) {
  const pos = [], vel = [];
  for (let i = 0; i < n; i++) { pos.push(new V3(i * 0.001, 1.0 + i * 0.0001, -i * 0.002)); vel.push(new V3(1.0, i * 0.0003, 0.5)); }
  const g = new V3(0, -9.81, 0), dt = 0.001;
  for (let s = 0; s < steps; s++)
    for (let i = 0; i < n; i++) {
      let v = vel[i].add(g.scale(dt));
      v = v.sub(v.normalize().scale(0.01 * dt * v.dot(v)));
      let p = pos[i].add(v.scale(dt));
      if (p.y < 0) { p = new V3(p.x, -p.y, p.z); v = new V3(v.x, -v.y * 0.9, v.z); }
      vel[i] = v; pos[i] = p;
    }
  let sum = new V3(0, 0, 0);
  for (const p of pos) sum = sum.add(p);
  console.log(`${Math.trunc(sum.x * 1000)} ${Math.trunc(sum.y * 1000)} ${Math.trunc(sum.z * 1000)}`);
}
function transform(n, frames) {
  const pts = [];
  for (let i = 0; i < n; i++) pts.push(new V3(i * 0.0001 - 5.0, (i % 100) * 0.1 - 5.0, (i % 37) * 0.2 - 3.0));
  const axis = new V3(0.3, 1.0, 0.2).normalize();
  const t0 = 1.0 / Math.tan(0.5), r0 = 1.0 / (0.1 - 100.0);
  const proj = [t0 / (16.0 / 9.0), 0, 0, 0, 0, t0, 0, 0, 0, 0, (0.1 + 100.0) * r0, -1, 0, 0, 2.0 * 0.1 * 100.0 * r0, 0];
  let acc = 0;
  for (let fr = 0; fr < frames; fr++) {
    const t = fr * 0.01, s = Math.sin(t * 0.5);
    const model = matmul([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, -10.0 - t, 1], rotation(axis.x * s, axis.y * s, axis.z * s, Math.cos(t * 0.5)));
    const a = matmul(proj, matmul(lookAt(new V3(t, 2.0, 5.0), new V3(0, 0, -10.0), new V3(0, 1, 0)), model));
    for (const p of pts) {
      let x = a[0] * p.x + a[4] * p.y + a[8] * p.z + a[12], y = a[1] * p.x + a[5] * p.y + a[9] * p.z + a[13];
      let z = a[2] * p.x + a[6] * p.y + a[10] * p.z + a[14];
      const w = a[3] * p.x + a[7] * p.y + a[11] * p.z + a[15];
      if (w !== 1.0 && w !== 0.0) { x /= w; y /= w; z /= w; }
      acc += x + y + z;
    }
  }
  console.log(String(Math.trunc(acc * 1000)));
}
const [work, n, k] = [process.argv[2], +process.argv[3], +process.argv[4]];
(work === "particles" ? particles : transform)(n, k);
