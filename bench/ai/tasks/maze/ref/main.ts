const text = new TextDecoder().decode(await new Response(Deno.stdin.readable).arrayBuffer());
const lines = text.split("\n");
const [w, h] = lines[0].trim().split(/\s+/).map(Number);
const g = lines.slice(1, 1 + h);
const dist = new Int32Array(w * h).fill(-1);
const q = new Int32Array(w * h);
let tail = 0;
for (let y = 0; y < h; y++) {
  for (let x = 0; x < w; x++) {
    if (g[y][x] === "S") {
      dist[y * w + x] = 0;
      q[tail++] = y * w + x;
    }
  }
}
let answer = -1;
const dx = [1, -1, 0, 0];
const dy = [0, 0, 1, -1];
for (let head = 0; head < tail; head++) {
  const c = q[head];
  const x = c % w;
  const y = Math.floor(c / w);
  if (g[y][x] === "E") {
    answer = dist[c];
    break;
  }
  for (let k = 0; k < 4; k++) {
    const nx = x + dx[k];
    const ny = y + dy[k];
    if (nx >= 0 && nx < w && ny >= 0 && ny < h && g[ny][nx] !== "#" && dist[ny * w + nx] < 0) {
      dist[ny * w + nx] = dist[c] + 1;
      q[tail++] = ny * w + nx;
    }
  }
}
console.log(answer);
