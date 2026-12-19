// ptree: 10 binary trees of depth n; the top levels are forked as tasks to a pool of THREADS worker_threads, each
// builds and counts its subtree (objects cannot cross workers), the main thread joins the counts.
import { Worker, isMainThread, parentPort } from "node:worker_threads";

const build = (d) => (d === 0 ? {} : { l: build(d - 1), r: build(d - 1) });
const count = (t) => (t.l ? 1 + count(t.l) + count(t.r) : 1);

if (isMainThread) {
  const n = Number(process.argv[2] ?? 16);
  const threads = Number(process.env.THREADS ?? 28);
  const workers = Array.from({ length: threads }, () => new Worker(new URL(import.meta.url)));
  const idle = [...workers], waiting = [];
  const run = (d) => new Promise((done) => { // a task on the next free worker
    const go = (w) => { w.once("message", (c) => { done(c); waiting.length ? waiting.shift()(w) : idle.push(w); }); w.postMessage(d); };
    idle.length ? go(idle.pop()) : waiting.push(go);
  });
  // fork-join: fork both children while the subtree is large and there are fewer tasks than 4 per thread
  const tree = (d, tasks) => d > 0 && tasks < 4 * threads
    ? Promise.all([tree(d - 1, 2 * tasks), tree(d - 1, 2 * tasks)]).then(([a, b]) => 1 + a + b)
    : run(d);
  let total = 0;
  for (let i = 0; i < 10; i++) total += await tree(n, 1);
  for (const w of workers) w.terminate();
  console.log(total);
} else {
  parentPort.on("message", (d) => parentPort.postMessage(count(build(d))));
}
