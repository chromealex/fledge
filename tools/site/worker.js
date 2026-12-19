// The worker of the playground (tools/site/play.js): runs fledge-play.wasm (tools/play) with the small WASI of
// fledge-play.mjs (src/wasm_glue.mjs): arguments, standard input, output, clocks and random numbers; no files, no
// network. A program that never ends only blocks this worker, which the page then stops.
import { run } from "./fledge-play.mjs";

let module = null;

async function compile(url) {
	if (WebAssembly.compileStreaming) {
		try {
			return await WebAssembly.compileStreaming(fetch(url));
		} catch (e) {
			// a server that does not say application/wasm: compile the bytes
		}
	}
	const r = await fetch(url);
	if (!r.ok) throw new Error(`cannot load ${url}: ${r.status}`);
	return WebAssembly.compile(await r.arrayBuffer());
}

onmessage = async ({ data }) => {
	const { mode, code, url } = data;
	let errors = "";
	try {
		if (!module) {
			module = await compile(url);
			postMessage({ kind: "ready" });
		}
		const t = performance.now();
		const exit = await run([mode], {
			wasm: module,
			stdin: code,
			stdout: text => postMessage({ kind: "out", text }),
			stderr: text => {
				errors = (errors + text).slice(-300);
				postMessage({ kind: "err", text });
			},
		});
		// src/wasm_glue.mjs tells a trap this way; the words are those of V8, JavaScriptCore and SpiderMonkey
		const full = exit === 134 && /wasm trap: .*(call stack size exceeded|too much recursion)/i.test(errors);
		postMessage({ kind: full ? "full" : "done", exit, ms: performance.now() - t });
	} catch (e) {
		postMessage({ kind: "fail", text: String(e && e.message || e) });
	}
};
