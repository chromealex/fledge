// psum: sum of the Collatz steps of 1..n; a pool of THREADS worker_threads takes chunks of 4096 (postMessage).
import { Worker, isMainThread, parentPort } from "node:worker_threads";

function steps(x) {
  let s = 0;
  while (x !== 1) {
    x = x % 2 === 0 ? x / 2 : 3 * x + 1;
    s++;
  }
  return s;
}

if (isMainThread) {
  const n = Number(process.argv[2] ?? 300000);
  const threads = Number(process.env.THREADS ?? 28);
  const CHUNK = 4096;
  let next = 1, total = 0;
  // each worker asks for the next chunk when it has sent the sum of the last one
  await Promise.all(Array.from({ length: threads }, () => new Promise((done) => {
    const w = new Worker(new URL(import.meta.url));
    const give = () => {
      if (next > n) { w.terminate(); return done(); }
      w.postMessage([next, Math.min(next + CHUNK, n + 1)]);
      next += CHUNK;
    };
    w.on("message", (s) => { total += s; give(); });
    give();
  })));
  console.log(total);
} else {
  parentPort.on("message", ([lo, hi]) => {
    let s = 0;
    for (let i = lo; i < hi; i++) s += steps(i);
    parentPort.postMessage(s);
  });
}
