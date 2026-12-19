// pmap: n slots out[i] = floor(sqrt(i)) in a SharedArrayBuffer, filled and summed by THREADS worker_threads (one block each).
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";

if (isMainThread) {
  const n = Number(process.argv[2] ?? 10000000);
  const threads = Number(process.env.THREADS ?? 28);
  const out = new SharedArrayBuffer(4 * n);
  const sums = await Promise.all(Array.from({ length: threads }, (_, k) => new Promise((done, fail) => {
    const lo = Math.floor((n * k) / threads), hi = Math.floor((n * (k + 1)) / threads);
    const w = new Worker(new URL(import.meta.url), { workerData: { out, lo, hi } });
    w.once("message", done).once("error", fail);
  })));
  console.log(sums.reduce((a, b) => a + b, 0));
} else {
  const { out, lo, hi } = workerData;
  const a = new Uint32Array(out);
  for (let i = lo; i < hi; i++) a[i] = Math.floor(Math.sqrt(i));
  let s = 0;
  for (let i = lo; i < hi; i++) s += a[i];
  parentPort.postMessage(s);
}
