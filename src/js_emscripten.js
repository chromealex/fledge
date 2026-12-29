// JavaScript that the C next to this file calls: a library for Emscripten, made by `fledge build --target
// wasm32-emscripten` (spec/interop.md). Give it to emcc when it links: --js-library THIS.js
addToLibrary({
	$PREjs__deps: ["PREjs_scratch", "PREjs_str", "PREjs_arr", "PREjs_flush", "PREjs_enter", "PREjs_leave"],
	$PREjs: "{}",
	// set when the program starts: the objects that C has handles of, and the functions it calls with them
	$PREjs__postset: () => `PREjs = (${PREjs_make})();`,
	PREjs_release__deps: ["$PREjs"],
	PREjs_release: p => PREjs.release(p),
	PREjs_keep__deps: ["$PREjs"],
	PREjs_keep: p => PREjs.keep(p),
	PREjs_memory__deps: ["$PREjs"],
	PREjs_memory: (p, n) => PREjs.memory(p, n),
/*ENTRIES*/
});

function PREjs_make() {
	class Exit {} // emcc has its own
	const memory = { get buffer() { return wasmMemory.buffer; } }, enc = new TextEncoder();
	const inst = { exports: {
		fledge_js_scratch: n => _PREjs_scratch(n),
		fledge_js_str: n => _PREjs_str(n),
		fledge_js_arr: (n, size) => _PREjs_arr(n, size),
		fledge_js_flush: () => _PREjs_flush(),
		fledge_js_enter: () => _PREjs_enter(),
		fledge_js_leave: () => _PREjs_leave(),
		get __indirect_function_table() { return wasmTable; },
	} };
/*GLUE*/
/*MODULES*/
	return {
		release: p => H.release(p),
		keep: p => H.put(H.get(p)),
		memory: (p, n) => H.put(new Uint8Array(memory.buffer, p >>> 0, n)),
/*IMPORTS*/
	};
}
