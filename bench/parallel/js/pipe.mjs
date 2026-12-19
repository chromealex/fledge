// pipe: producer worker -> THREADS mix workers -> collector (main thread), over two bounded queues of 1024:
// ring buffers in SharedArrayBuffers guarded by an Atomics lock, with Atomics.wait/notify when full or empty.
import { Worker, isMainThread, workerData } from "node:worker_threads";

const CAP = 1024, END = -1;

class Queue { // header: lock, head, tail, count (count is also the word to wait on)
  static buffer() { return new SharedArrayBuffer(16 + 4 * CAP); }
  constructor(sab) { this.h = new Int32Array(sab, 0, 4); this.d = new Int32Array(sab, 16, CAP); }
  lock() { while (Atomics.compareExchange(this.h, 0, 0, 1) !== 0) Atomics.wait(this.h, 0, 1); }
  unlock() { Atomics.store(this.h, 0, 0); Atomics.notify(this.h, 0, 1); }
  waitWhile(full) { // called with the lock held; returns with the lock held
    for (let c; (c = this.h[3]) === full;) { this.unlock(); Atomics.wait(this.h, 3, c); this.lock(); }
  }
  put(v) {
    this.lock();
    this.waitWhile(CAP);
    const h = this.h;
    this.d[h[2]] = v; h[2] = (h[2] + 1) % CAP;
    Atomics.add(h, 3, 1);
    this.unlock();
    Atomics.notify(h, 3, 1); // the sleepers all wait for the same thing (all on empty or all on full)
  }
  take() {
    this.lock();
    this.waitWhile(0);
    const h = this.h, v = this.d[h[1]];
    h[1] = (h[1] + 1) % CAP;
    Atomics.sub(h, 3, 1);
    this.unlock();
    Atomics.notify(h, 3, 1);
    return v;
  }
}

function mix(x) {
  let h = x >>> 0;
  for (let i = 0; i < 100; i++) h = (Math.imul(h, 1664525) + 1013904223) >>> 0;
  return h;
}

if (isMainThread) {
  const n = Number(process.argv[2] ?? 200000);
  const threads = Number(process.env.THREADS ?? 28);
  const a = Queue.buffer(), b = Queue.buffer();
  const start = (role) => new Worker(new URL(import.meta.url), { workerData: { role, a, b, n, threads } });
  const workers = [start("producer"), ...Array.from({ length: threads }, () => start("mix"))];
  const results = new Queue(b);
  let total = 0;
  for (let i = 0; i < n; i++) total += results.take() >>> 0;
  console.log(total);
  await Promise.all(workers.map((w) => new Promise((done) => w.once("exit", done))));
} else {
  const { role, a, b, n, threads } = workerData;
  const values = new Queue(a), results = new Queue(b);
  if (role === "producer") {
    for (let i = 0; i < n; i++) values.put(i);
    for (let t = 0; t < threads; t++) values.put(END);
  } else {
    for (let x; (x = values.take()) !== END;) results.put(mix(x) | 0);
  }
}
