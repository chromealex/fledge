// wcount: the file is read into a SharedArrayBuffer, cut at whitespace into THREADS parts; each worker_thread counts its
// part in its own Map, the main thread merges the maps.
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";
import { readFileSync } from "node:fs";

const space = (c) => c === 32 || (c >= 9 && c <= 13); // ASCII whitespace: space \t \n \v \f \r

if (isMainThread) {
  const threads = Number(process.env.THREADS ?? 28);
  const file = readFileSync(process.argv[2]);
  const sab = new SharedArrayBuffer(file.length);
  const bytes = new Uint8Array(sab);
  bytes.set(file);
  const cuts = [0];
  for (let k = 1; k < threads; k++) {
    let p = Math.max(cuts[k - 1], Math.floor((bytes.length * k) / threads));
    while (p < bytes.length && !space(bytes[p])) p++;
    cuts.push(p);
  }
  cuts.push(bytes.length);
  const maps = await Promise.all(cuts.slice(1).map((hi, k) => new Promise((done, fail) => {
    new Worker(new URL(import.meta.url), { workerData: { sab, lo: cuts[k], hi } }).once("message", done).once("error", fail);
  })));
  const counts = maps.shift();
  for (const m of maps) for (const [w, c] of m) counts.set(w, (counts.get(w) ?? 0) + c);
  let total = 0;
  for (const c of counts.values()) total += c;
  const top = [...counts].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)).slice(0, 10);
  console.log([`words ${total} distinct ${counts.size}`, ...top.map(([w, c]) => `${w} ${c}`)].join("\n"));
} else {
  const { sab, lo, hi } = workerData;
  // latin1 keeps one char per byte, so the words compare like bytes
  const text = Buffer.from(sab, lo, hi - lo).toString("latin1");
  const counts = new Map();
  for (let i = 0; i < text.length;) {
    while (i < text.length && space(text.charCodeAt(i))) i++;
    const s = i;
    while (i < text.length && !space(text.charCodeAt(i))) i++;
    if (i > s) {
      const w = text.slice(s, i);
      counts.set(w, (counts.get(w) ?? 0) + 1);
    }
  }
  parentPort.postMessage(counts);
}
