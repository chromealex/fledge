// Preloaded into Node.js and Bun (NODE_OPTIONS=--require / bun --preload) by bench.py: os.cpus() and
// os.availableParallelism() report THREADS cores, so that the unchanged Benchmarks Game programs, which start one
// worker per core, can be run with 1, 4, 8, 16 and 28 threads. Programs of bench/parallel read THREADS themselves.
const os = require("os");
const n = parseInt(process.env.THREADS || "0", 10);
if (n > 0) {
	const cpus = os.cpus();
	os.cpus = () => Array.from({ length: n }, (_, i) => cpus[i % cpus.length]);
	os.availableParallelism = () => n;
}
