// utree: an irregular tree; every node at depth k < n - 8 is a task on a pool of THREADS worker_threads that returns
// its children, which the main thread forks as new tasks (async recursion); deeper nodes are plain recursion in the worker.
import { Worker, isMainThread, parentPort } from "node:worker_threads";

function fmix32(x) {
  x ^= x >>> 16; x = Math.imul(x, 0x85ebca6b);
  x ^= x >>> 13; x = Math.imul(x, 0xc2b2ae35);
  return (x ^ (x >>> 16)) >>> 0;
}

function work(h) {
  let w = h;
  for (let r = 0; r < 100; r++) w = fmix32(w + r);
  return w;
}

function subtree(id, k, n, acc) { // plain recursion: acc = [nodes, sum]
  const h = fmix32(id);
  acc[0]++; acc[1] += work(h);
  if (k < n) for (let c = 0; c < h % 5; c++) subtree((h + c + 1) >>> 0, k + 1, n, acc);
  return acc;
}

if (isMainThread) {
  const n = Number(process.argv[2] ?? 15);
  const threads = Number(process.env.THREADS ?? 28);
  const workers = Array.from({ length: threads }, () => new Worker(new URL(import.meta.url)));
  const idle = [...workers], waiting = [];
  const run = (job) => new Promise((done) => { // a task on the next free worker
    const go = (w) => { w.once("message", (r) => { done(r); waiting.length ? waiting.shift()(w) : idle.push(w); }); w.postMessage(job); };
    idle.length ? go(idle.pop()) : waiting.push(go);
  });
  let nodes = 0, sum = 0n;
  const node = async (id, k) => {
    const r = await run([id, k, n]);
    nodes += r.nodes; sum += BigInt(r.sum);
    await Promise.all(r.kids.map((c) => node(c, k + 1)));
  };
  await node(1, 0);
  for (const w of workers) w.terminate();
  console.log(`nodes ${nodes} sum ${sum}`);
} else {
  parentPort.on("message", ([id, k, n]) => {
    if (k >= n - 8) {
      const [nodes, sum] = subtree(id, k, n, [0, 0]);
      return parentPort.postMessage({ nodes, sum, kids: [] });
    }
    const h = fmix32(id), kids = [];
    for (let c = 0; c < h % 5; c++) kids.push((h + c + 1) >>> 0);
    parentPort.postMessage({ nodes: 1, sum: work(h), kids });
  });
}
