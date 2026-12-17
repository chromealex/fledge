// audio workloads in JavaScript with Float32Array; see snd.fdg.
const RATE = 44100;
function tone(freq, shape) {
  const out = new Float32Array(RATE), step = freq / RATE;
  let ph = 0;
  for (let i = 0; i < RATE; i++) {
    let v;
    if (shape === 1) v = ph < 0.5 ? 1 : -1;
    else if (shape === 2) v = 2 * ph - 1;
    else if (shape === 3) v = ph < 0.5 ? 4 * ph - 1 : 3 - 4 * ph;
    else v = Math.sin(2 * Math.PI * ph);
    out[i] = v;
    ph += step;
    ph -= Math.floor(ph);
  }
  return out;
}
function total(s) {
  let t = 0;
  for (let i = 0; i < s.length; i++) t += s[i];
  return Math.trunc(t * 1000);
}
const [work, n] = [process.argv[2], +process.argv[3]];
if (work === "tones") {
  let t = 0;
  for (let i = 0; i < n; i++) t += total(tone(100 + (i % 50) * 10, i % 4));
  console.log(String(t));
} else {
  const parts = [];
  for (let i = 0; i < 8; i++) parts.push(tone(220 + i * 55, i % 4));
  const frames = RATE * 60, track = new Float32Array(frames * 2), g = Math.fround(0.01);
  for (let i = 0; i < n; i++) {
    const at = Math.floor(((i % 59) + (i % 7) * 0.1) * RATE + 0.5), src = parts[i % 8];
    const end = Math.min(src.length, frames - at);
    for (let f = 0; f < end; f++) {
      const v = Math.fround(src[f] * g);
      track[(at + f) * 2] += v;
      track[(at + f) * 2 + 1] += v;
    }
  }
  for (let i = 0; i < track.length; i++) track[i] *= 0.5;
  console.log(String(total(track)));
}
