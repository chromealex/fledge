// JavaScript side of the standard module js (std/js.fdg), for `fledge build --target wasm32-browser`.
// The glue converts values: a ptr parameter arrives as the object, a ptr result becomes a handle.
export function fledge_js_release() {} // given by the glue
export function fledge_js_keep() {}
export function fledge_js_memory() {}
export const fdg_js_global = name => globalThis[name];
export const fdg_js_get = (o, k) => o[k];
export const fdg_js_get_num = (o, k) => Number(o[k]);
export const fdg_js_get_str = (o, k) => String(o[k] ?? "");
export const fdg_js_get_bool = (o, k) => !!o[k];
export const fdg_js_set = (o, k, v) => { o[k] = v; };
export const fdg_js_set_num = fdg_js_set;
export const fdg_js_set_str = fdg_js_set;
export const fdg_js_set_bool = fdg_js_set;
export const fdg_js_call = (o, m, a) => o[m](...a);
export const fdg_js_new = (c, a) => new c(...a);
export const fdg_js_apply = (f, a) => f(...a);
export const fdg_js_num = x => x;
export const fdg_js_str = s => s;
export const fdg_js_bool = b => b;
export const fdg_js_to_num = p => Number(p);
export const fdg_js_to_str = p => (p === undefined || p === null ? "" : String(p));
export const fdg_js_to_bool = p => !!p;
export const fdg_js_typeof = p => (p === null ? "null" : typeof p);
export const fdg_js_is = (p, c) => typeof globalThis[c] === "function" && p instanceof globalThis[c];
export const fdg_js_length = p => p?.length ?? 0;
export const fdg_js_at = (p, i) => p[i];
export const fdg_js_array = () => [];
export const fdg_js_object = () => ({});
export const fdg_js_list = a => a;
export const fdg_js_parse = s => JSON.parse(s);
export const fdg_js_stringify = p => JSON.stringify(p) ?? "";
export const fdg_js_func = (ps, body) => new Function(...ps.split(",").map(s => s.trim()).filter(s => s), body);
export const fdg_js_callback = f => (...a) => f(a);
export const fdg_js_then = (p, ok, err) => { Promise.resolve(p).then(ok, err); };
export function fdg_js_frames(f) {
	const raf = globalThis.requestAnimationFrame ?? (g => setTimeout(() => g(performance.now()), 16));
	const step = t => { if (f(t)) raf(step); };
	raf(step);
}
export const fdg_js_later = (ms, f) => { setTimeout(f, ms); };
export const fdg_js_log = s => console.log(s);
export const fdg_js_f32s = a => a.slice();
export const fdg_js_f64s = a => a.slice();
export const fdg_js_i32s = a => a.slice();
export const fdg_js_u16s = a => a.slice();
export const fdg_js_u8s = a => a.slice();
export function fdg_js_read(p, into) {
	const n = Math.min(p.length, into.length);
	into.set(p.subarray ? p.subarray(0, n) : Array.from(p).slice(0, n));
	return n;
}
export const fdg_js_read_u8 = fdg_js_read;
