// Runs PROGRAM.wasm, a Fledge program built with `fledge build --target wasm32-browser` (experimental).
// In a page:  import { run } from "./PROGRAM.mjs"; const code = await run(["arg"], { stdout: t => ..., stderr: t => ... });
// With node:  node PROGRAM.mjs ARGS
// The program gets its arguments, output, clocks, random numbers and stdin (opts.stdin, a string or bytes); it has
// no files and no environment. Without stdout/stderr callbacks lines go to the console (in node: to fd 1 and 2).
/*FLEDGE_IMPORTS*/
const node = typeof process === "object" && !!process.versions?.node;

class Exit {
	constructor(code) { this.code = code; }
}

export async function run(args = [], opts = {}) {
	return (await start(args, opts)).code;
}

// Runs main like `run` and gives { code, exports }: exports has the program's `@export fn`s (spec/interop.md), which
// JavaScript may call after main returned, as the event handlers and callbacks given to JavaScript are.
export async function start(args = [], opts = {}) {
	const fs = node ? await import("node:fs") : null;
	const enc = new TextEncoder();
	// output: callbacks get whole lines where possible, as text
	const sink = (fd, cb) => {
		if (cb) {
			const dec = new TextDecoder();
			return { write: b => cb(dec.decode(b, { stream: true })), end() {} };
		}
		if (fs) {
			return {
				write(b) { for (let k = 0; k < b.length;) { try { k += fs.writeSync(fd, b, k); } catch (e) { if (e.code !== "EAGAIN") throw e; } } },
				end() {},
			};
		}
		const dec = new TextDecoder(), log = fd === 1 ? console.log : console.error;
		let line = "";
		return {
			write(b) {
				line += dec.decode(b, { stream: true });
				for (let i; (i = line.indexOf("\n")) >= 0; line = line.slice(i + 1)) log(line.slice(0, i));
			},
			end() { if (line) log(line); line = ""; },
		};
	};
	const out = [null, sink(1, opts.stdout), sink(2, opts.stderr)];
	let input = typeof opts.stdin === "string" ? enc.encode(opts.stdin) : opts.stdin || null, at = 0;
	const argv = ["PROGRAM.wasm", ...args].map(a => enc.encode(a + "\0"));

	let memory, inst;
	const view = () => new DataView(memory.buffer);
	const bytes = (p, n) => new Uint8Array(memory.buffer, p, n);
	const iovs = (p, n) => {
		const v = view(), r = [];
		for (let i = 0; i < n; i++) r.push(bytes(v.getUint32(p + 8 * i, true), v.getUint32(p + 8 * i + 4, true)));
		return r;
	};
	const strings = (list, ptrs, buf) => {
		const v = view();
		for (const s of list) {
			v.setUint32(ptrs, buf, true);
			ptrs += 4;
			bytes(buf, s.length).set(s);
			buf += s.length;
		}
		return 0;
	};
	const sizes = (list, a, b) => {
		view().setUint32(a, list.length, true);
		view().setUint32(b, list.reduce((n, s) => n + s.length, 0), true);
		return 0;
	};
	const now = id => (id === 0 ? BigInt(Date.now()) * 1000000n : BigInt(Math.round(performance.now() * 1e6)));
	const wasi = {
		args_sizes_get: (a, b) => sizes(argv, a, b),
		args_get: (a, b) => strings(argv, a, b),
		environ_sizes_get: (a, b) => sizes([], a, b),
		environ_get: () => 0,
		clock_res_get: (id, p) => (view().setBigUint64(p, 1000n, true), 0),
		clock_time_get: (id, prec, p) => (view().setBigUint64(p, now(id), true), 0),
		random_get(p, n) {
			for (let k = 0; k < n; k += 65536) crypto.getRandomValues(bytes(p + k, Math.min(65536, n - k)));
			return 0;
		},
		fd_write(fd, p, n, done) {
			if (fd !== 1 && fd !== 2) return 8; // EBADF
			let k = 0;
			for (const b of iovs(p, n)) {
				out[fd].write(b.slice());
				k += b.length;
			}
			view().setUint32(done, k, true);
			return 0;
		},
		fd_read(fd, p, n, done) {
			if (fd !== 0) return 8;
			let k = 0;
			for (const b of iovs(p, n)) {
				if (fs && !opts.stdin) {
					let r = 0;
					try { r = fs.readSync(0, b, 0, b.length, null); } catch (e) { if (e.code !== "EOF") throw e; }
					k += r;
					if (r < b.length) break;
					continue;
				}
				const r = input ? Math.min(b.length, input.length - at) : 0;
				if (r > 0) b.set(input.subarray(at, at + r));
				at += r;
				k += r;
				if (r < b.length) break;
			}
			view().setUint32(done, k, true);
			return 0;
		},
		fd_fdstat_get(fd, p) {
			if (fd > 2) return 8;
			const v = view();
			for (let i = 0; i < 24; i++) v.setUint8(p + i, 0);
			v.setUint8(p, 2); // a character device
			v.setBigUint64(p + 8, 0xffffffffn, true);
			return 0;
		},
		fd_fdstat_set_flags: () => 0,
		fd_prestat_get: () => 8, // no folders
		fd_close: () => 0,
		fd_seek: () => 70, // ESPIPE
		sched_yield: () => 0,
		poll_oneoff(inp, evs, n, done) {
			// only clocks: wait for the first one, then report all
			const v = view();
			let wait = 0n;
			for (let i = 0; i < n; i++) {
				const s = inp + 48 * i;
				if (v.getUint8(s + 8) !== 0) continue;
				const t = v.getBigUint64(s + 24, true), abs = v.getUint16(s + 40, true) & 1;
				const w = abs ? t - now(v.getUint32(s + 16, true)) : t;
				if (i === 0 || w < wait) wait = w;
			}
			const end = performance.now() + Number(wait) / 1e6;
			while (performance.now() < end) {}
			for (let i = 0; i < n; i++) {
				const s = inp + 48 * i, e = evs + 32 * i;
				v.setBigUint64(e, v.getBigUint64(s, true), true);
				v.setUint16(e + 8, v.getUint8(s + 8) === 0 ? 0 : 52, true);
				v.setUint8(e + 10, v.getUint8(s + 8));
			}
			v.setUint32(done, n, true);
			return 0;
		},
		proc_exit(code) {
			throw new Exit(code);
		},
	};
	// everything else (files, sockets): not here
	const imports = { wasi_snapshot_preview1: new Proxy(wasi, { get: (o, k) => o[k] ?? (() => 52) }) }; // ENOSYS
	/*FLEDGE_JS*/

	const url = opts.wasm ?? new URL("PROGRAM.wasm", import.meta.url);
	if (url instanceof URL && fs) inst = (await WebAssembly.instantiate(fs.readFileSync(url), imports)).instance;
	else if (url instanceof URL || typeof url === "string") {
		const r = fetch(url);
		inst = WebAssembly.instantiateStreaming
			? (await WebAssembly.instantiateStreaming(r, imports)).instance
			: (await WebAssembly.instantiate(await (await r).arrayBuffer(), imports)).instance;
	} else {
		const r = await WebAssembly.instantiate(url, imports); // bytes give {instance, module}, a module an instance
		inst = r.instance ?? r;
	}
	memory = inst.exports.memory;
	let code = 0;
	try {
		if (inst.exports._start) inst.exports._start();
		else {
			// a reactor (spec/interop.md): main returns, and the instance stays for calls from JavaScript
			inst.exports._initialize?.();
			code = inst.exports.fledge_js_start();
		}
	} catch (e) {
		if (!(e instanceof Exit)) {
			// a trap: a stack overflow, or a bug
			out[2].write(enc.encode(`wasm trap: ${e.message}\n`));
			code = 134;
		} else code = e.code;
	}
	out[1].end();
	out[2].end();
	return { code, exports: /*FLEDGE_EXPORTS*/ {} };
}

if (node && process.argv[1]) {
	const { realpathSync } = await import("node:fs");
	const { pathToFileURL } = await import("node:url");
	if (pathToFileURL(realpathSync(process.argv[1])).href === import.meta.url) process.exitCode = await run(process.argv.slice(2));
}
