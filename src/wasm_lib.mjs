// The Fledge library STEM for JavaScript, made by `fledge build --target wasm32-browser --lib shared` (experimental).
// In a page or node:  import { load } from "./STEM.mjs"; const lib = await load(); lib.add(2, 3);
// str goes in and out as JS strings, arrays of numbers as typed arrays (Float32Array for [f32], BigInt64Array for
// [long]; their items are written back), long and u64 as BigInt. After a call, lib.error() is null or the error.
// opts.wasm may be a URL, bytes or a WebAssembly.Module instead of PROGRAM.wasm next to this file;
// opts.stdout and opts.stderr get what the library prints (else the console).
// NOTE
const node = typeof process === "object" && !!process.versions?.node;

export async function load(opts = {}) {
	const enc = new TextEncoder(), dec = new TextDecoder();
	let x;
	const u8 = (p, n) => new Uint8Array(x.memory.buffer, p, n);
	const view = () => new DataView(x.memory.buffer);
	const cstr = p => {
		if (!p) return null;
		const m = new Uint8Array(x.memory.buffer);
		let e = p;
		while (m[e]) e++;
		return dec.decode(m.subarray(p, e));
	};
	// output by lines
	const sink = (cb, log) => {
		let line = "";
		const d = new TextDecoder();
		return b => {
			const t = d.decode(b, { stream: true });
			if (cb) return cb(t);
			line += t;
			for (let i; (i = line.indexOf("\n")) >= 0; line = line.slice(i + 1)) log(line.slice(0, i));
		};
	};
	const out = [null, sink(opts.stdout, console.log), sink(opts.stderr, console.error)];
	const now = id => (id === 0 ? BigInt(Date.now()) * 1000000n : BigInt(Math.round(performance.now() * 1e6)));
	// a small WASI: output, clocks and random numbers; no files, arguments or environment
	const wasi = {
		args_sizes_get: (a, b) => (view().setUint32(a, 0, true), view().setUint32(b, 0, true), 0),
		args_get: () => 0,
		environ_sizes_get: (a, b) => (view().setUint32(a, 0, true), view().setUint32(b, 0, true), 0),
		environ_get: () => 0,
		clock_res_get: (id, p) => (view().setBigUint64(p, 1000n, true), 0),
		clock_time_get: (id, prec, p) => (view().setBigUint64(p, now(id), true), 0),
		random_get(p, n) {
			for (let k = 0; k < n; k += 65536) crypto.getRandomValues(u8(p + k, Math.min(65536, n - k)));
			return 0;
		},
		fd_write(fd, p, n, done) {
			if (fd !== 1 && fd !== 2) return 8; // EBADF
			const v = view();
			let k = 0;
			for (let i = 0; i < n; i++) {
				const b = u8(v.getUint32(p + 8 * i, true), v.getUint32(p + 8 * i + 4, true)).slice();
				out[fd](b);
				k += b.length;
			}
			view().setUint32(done, k, true);
			return 0;
		},
		fd_fdstat_get(fd, p) {
			if (fd > 2) return 8;
			for (let i = 0; i < 24; i++) view().setUint8(p + i, 0);
			view().setUint8(p, 2);
			return 0;
		},
		fd_prestat_get: () => 8,
		fd_close: () => 0,
		fd_seek: () => 70,
		sched_yield: () => 0,
		proc_exit(code) {
			throw new Error(`the library STEM called exit(${code})`);
		},
	};
	const imports = { wasi_snapshot_preview1: new Proxy(wasi, { get: (o, k) => o[k] ?? (() => 52) }) }; // ENOSYS
	const url = opts.wasm ?? new URL("PROGRAM.wasm", import.meta.url);
	let inst;
	if (url instanceof URL && node && url.protocol === "file:") {
		const fs = await import("node:fs");
		inst = (await WebAssembly.instantiate(fs.readFileSync(url), imports)).instance;
	} else if (url instanceof URL || typeof url === "string") {
		const r = fetch(url);
		inst = WebAssembly.instantiateStreaming
			? (await WebAssembly.instantiateStreaming(r, imports)).instance
			: (await WebAssembly.instantiate(await (await r).arrayBuffer(), imports)).instance;
	} else {
		const r = await WebAssembly.instantiate(url, imports);
		inst = r.instance ?? r;
	}
	x = inst.exports;
	x._initialize?.();
	return {
		// FUNCTIONS
		/** the exports of the module itself, for what is not above */
		exports: x,
	};
}
