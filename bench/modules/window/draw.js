// window workloads in JavaScript on a Uint8Array RGBA framebuffer, with the same drawing rules as Fledge's;
// see draw.fdg.
const W = 1280, H = 720, px = new Uint8Array(W * H * 4);
function put(i, c) { px[i] = (c >> 16) & 255; px[i + 1] = (c >> 8) & 255; px[i + 2] = c & 255; px[i + 3] = 255; }
function rect(x, y, rw, rh, c) {
  const x0 = Math.max(x, 0), y0 = Math.max(y, 0), x1 = Math.min(x + rw, W), y1 = Math.min(y + rh, H);
  if (x0 >= x1 || y0 >= y1) return;
  const q = new Uint8Array([(c >> 16) & 255, (c >> 8) & 255, c & 255, 255]), word = new Uint32Array(q.buffer)[0];
  const v = new Uint32Array(px.buffer);
  for (let r = y0; r < y1; r++) v.fill(word, r * W + x0, r * W + x1);
}
function line(x0, y0, x1, y1, c) {
  const dx = Math.abs(x1 - x0), dy = -Math.abs(y1 - y0), sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1;
  let e = dx + dy;
  for (;;) {
    if (x0 >= 0 && y0 >= 0 && x0 < W && y0 < H) put((y0 * W + x0) * 4, c);
    if (x0 === x1 && y0 === y1) break;
    const e2 = 2 * e;
    if (e2 >= dy) { e += dy; x0 += sx; }
    if (e2 <= dx) { e += dx; y0 += sy; }
  }
}
function circle(cx, cy, r, c) {
  for (let dy = -r; dy <= r; dy++) {
    let dx = 0;
    while ((dx + 1) * (dx + 1) + dy * dy <= r * r) dx++;
    if (cy + dy >= 0 && cy + dy < H) rect(cx - dx, cy + dy, 2 * dx + 1, 1, c);
  }
}
function blit(src, sw, sh, x, y) {
  for (let sy = 0; sy < sh; sy++) {
    if (y + sy < 0 || y + sy >= H) continue;
    for (let sx = 0; sx < sw; sx++) {
      if (x + sx < 0 || x + sx >= W) continue;
      const s = (sy * sw + sx) * 4, d = ((y + sy) * W + x + sx) * 4, a = src[s + 3], na = 255 - a;
      if (a === 255) { px.set(src.subarray(s, s + 4), d); continue; }
      if (a === 0) continue;
      for (let k = 0; k < 3; k++) px[d + k] = Math.floor((src[s + k] * a + px[d + k] * na + 127) / 255);
      px[d + 3] = a + Math.floor((px[d + 3] * na + 127) / 255);
    }
  }
}
const [work, frames] = [process.argv[2], +process.argv[3]];
const sprite = new Uint8Array(32 * 32 * 4);
for (let y = 0; y < 32; y++) for (let x = 0; x < 32; x++) sprite.set([x * 8, y * 8, 0x80, (x + y) * 4], (y * 32 + x) * 4);
for (let f = 0; f < frames; f++) {
  rect(0, 0, W, H, 0x102030);
  if (work === "shapes") {
    for (let i = 0; i < 300; i++) rect((i * 37 + f * 3) % 1300 - 20, (i * 53 + f) % 740 - 20, 10 + i % 90, 8 + i % 60, i * 0x10101 + f);
    for (let i = 0; i < 100; i++) line((i * 13 + f) % 1280, (i * 7) % 720, (i * 29 + 400) % 1280, (i * 31 + f * 2) % 720, 0xFFFFFF - i);
    for (let i = 0; i < 50; i++) circle((i * 97 + f * 5) % 1280, (i * 61 + f) % 720, 5 + i % 30, 0x00FF00 + i * 3);
  } else {
    for (let i = 0; i < 400; i++) blit(sprite, 32, 32, (i * 41 + f * 7) % 1300 - 16, (i * 23 + f * 3) % 740 - 16);
  }
}
let s = 0;
for (let i = 0; i < px.length; i++) s = (s * 31 + px[i]) % 1099511627776;
console.log(String(s));
