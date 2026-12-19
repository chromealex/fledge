// psort: n 31-bit numbers in a SharedArrayBuffer; THREADS worker_threads fill and sort one block each, then pairs of
// sorted runs are merged in parallel rounds between two shared buffers.
import { Worker, isMainThread, parentPort } from "node:worker_threads";

function fmix32(x) {
  x ^= x >>> 16; x = Math.imul(x, 0x85ebca6b);
  x ^= x >>> 13; x = Math.imul(x, 0xc2b2ae35);
  return (x ^ (x >>> 16)) >>> 0;
}

if (isMainThread) {
  const n = Number(process.argv[2] ?? 5000000);
  const threads = Number(process.env.THREADS ?? 28);
  const bufs = [new SharedArrayBuffer(4 * n), new SharedArrayBuffer(4 * n)];
  const workers = Array.from({ length: threads }, () => new Worker(new URL(import.meta.url)));
  const call = (w, job) => new Promise((done) => { w.once("message", done); w.postMessage(job); });
  // runs: [lo, hi) sorted blocks, one per thread
  let runs = Array.from({ length: threads }, (_, k) => [Math.floor((n * k) / threads), Math.floor((n * (k + 1)) / threads)]);
  await Promise.all(runs.map(([lo, hi], k) => call(workers[k], { op: "sort", buf: bufs[0], lo, hi })));
  let src = 0;
  while (runs.length > 1) { // merge runs 2i and 2i+1 into the other buffer (an odd last run is copied)
    const next = [];
    for (let i = 0; i < runs.length; i += 2) next.push([runs[i][0], (runs[i + 1] ?? runs[i])[1], runs[i][1]]);
    await Promise.all(next.map(([lo, hi, mid], k) => call(workers[k], { op: "merge", from: bufs[src], to: bufs[1 - src], lo, mid, hi })));
    runs = next.map(([lo, hi]) => [lo, hi]);
    src = 1 - src;
  }
  for (const w of workers) w.terminate();
  const a = new Int32Array(bufs[src]);
  let sum = 0n, part = 0;
  for (let i = 0; i < n; i++) {
    part += a[i];
    if ((i & 0xfffff) === 0xfffff) { sum += BigInt(part); part = 0; } // keep the Number part below 2^53
  }
  sum += BigInt(part);
  console.log([sum, a[0], a[n >> 2], a[n >> 1], a[Math.floor((3 * n) / 4)], a[n - 1]].join(" "));
} else {
  parentPort.on("message", (job) => {
    if (job.op === "sort") {
      const a = new Int32Array(job.buf, 4 * job.lo, job.hi - job.lo);
      for (let i = 0; i < a.length; i++) a[i] = fmix32(job.lo + i) >>> 1;
      a.sort();
    } else {
      const { lo, mid, hi } = job, x = new Int32Array(job.from), y = new Int32Array(job.to);
      let i = lo, j = mid, k = lo;
      while (i < mid && j < hi) y[k++] = x[i] <= x[j] ? x[i++] : x[j++];
      while (i < mid) y[k++] = x[i++];
      while (j < hi) y[k++] = x[j++];
    }
    parentPort.postMessage(0);
  });
}
