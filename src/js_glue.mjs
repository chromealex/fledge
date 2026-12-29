	// ---- JavaScript interop (spec/interop.md), pasted into the glue by `fledge build --target wasm32-browser` ----
	// Handles: a `ptr` that JavaScript gives to Fledge is an index into objs; 0 is null and undefined.
	const objs = [undefined], free = [];
	const H = {
		put(o) {
			if (o === undefined || o === null) return 0;
			const i = free.length ? free.pop() : objs.length;
			objs[i] = o;
			return i;
		},
		get: i => objs[i],
		release(i) {
			if (i > 0 && objs[i] !== undefined) {
				objs[i] = undefined;
				free.push(i);
			}
		},
		// the object, and the handle given back
		take(i) {
			const o = objs[i];
			H.release(i);
			return o;
		},
	};
	const dec = new TextDecoder();
	const X = () => inst.exports;
	const VIEW = { i32: Int32Array, u32: Uint32Array, i64: BigInt64Array, u64: BigUint64Array, f64: Float64Array, f32: Float32Array, bool: Uint8Array, i8: Int8Array, u8: Uint8Array, i16: Int16Array, u16: Uint16Array, ptr: Uint32Array };
	const u32 = p => new Uint32Array(memory.buffer, p, 1)[0];
	let all = new Uint8Array(0);
	const F = {
		// all of wasm memory; its buffer is another one after it grew
		bytes: () => all.buffer === memory.buffer ? all : (all = new Uint8Array(memory.buffer)),
		text(p, n) {
			const b = F.bytes();
			p >>>= 0;
			if (n > 24) return dec.decode(b.subarray(p, p + n));
			// names of settings and fields: a decoder takes longer to start than this
			let s = "";
			for (let i = p; i < p + n; i++) {
				if (b[i] > 127) return dec.decode(b.subarray(p, p + n));
				s += String.fromCharCode(b[i]);
			}
			return s;
		},
		// the items of a Fledge array as a typed array over wasm memory, valid until the call returns
		view(t, p, n) {
			const V = VIEW[t];
			if (t === "ptr") return Array.from(new Uint32Array(memory.buffer, p, n), H.get);
			if (p % V.BYTES_PER_ELEMENT) return new V(memory.buffer.slice(p, p + n * V.BYTES_PER_ELEMENT));
			return new V(memory.buffer, p, n);
		},
		// a Fledge str (tn_str: length, then the bytes) and array (tn_arr: length, room, items)
		str(p) {
			const n = u32(p);
			return dec.decode(new Uint8Array(memory.buffer, p + 4, n));
		},
		arr(t, p) {
			const v = new Uint32Array(memory.buffer, p, 3);
			const r = F.view(t, v[2], v[0]);
			return t === "ptr" ? r : r.slice();
		},
		mkstr(s) {
			const b = enc.encode(String(s));
			const p = X().fledge_js_scratch(b.length);
			new Uint8Array(memory.buffer, p, b.length).set(b);
			return X().fledge_js_str(b.length);
		},
		mkarr(t, a) {
			const V = VIEW[t];
			const items = t === "ptr" ? Array.from(a, H.put) : t === "i64" || t === "u64" ? Array.from(a, x => BigInt(x)) : a;
			const p = X().fledge_js_scratch(items.length * V.BYTES_PER_ELEMENT);
			new V(memory.buffer, p, items.length).set(items);
			return X().fledge_js_arr(items.length, V.BYTES_PER_ELEMENT);
		},
		// JavaScript value -> wasm value of a Fledge type; handles made here are listed in tmp
		in(t, v, tmp) {
			switch (t) {
				case "i32": return v | 0;
				case "u32": return v >>> 0;
				case "i8": return v << 24 >> 24;
				case "i16": return v << 16 >> 16;
				case "u8": return v & 255;
				case "u16": return v & 65535;
				case "i64": case "u64": {
					if (typeof v === "bigint") return v;
					// the largest values of the type round up to a number just above it
					const n = BigInt(Math.trunc(Number(v))), top = t === "u64" ? 0xffffffffffffffffn : 0x7fffffffffffffffn;
					return n > top ? top : n;
				}
				case "f64": case "f32": return +v;
				case "bool": return v ? 1 : 0;
				case "ptr": { const h = H.put(v); if (tmp) tmp.push(h); return h; }
				case "str": return F.mkstr(v);
				default: if (t[0] === "[") return F.mkarr(t.slice(1), v);
			}
			throw new TypeError(`fledge: no JavaScript value for ${JSON.stringify(t)}`);
		},
		// wasm value of a Fledge type -> JavaScript value; `own`: a ptr result whose handle JavaScript takes over
		out(t, v, own) {
			switch (t) {
				case "void": return undefined;
				case "u32": return v >>> 0;
				case "i64": return Number(v);
				case "u64": return Number(BigInt.asUintN(64, v));
				case "bool": return v !== 0;
				case "ptr": return own ? H.take(v) : H.get(v);
				case "str": return F.str(v);
				default: if (typeof t === "string" && t[0] === "[") return F.arr(t.slice(1), v);
			}
			return v;
		},
		// calls a Fledge function: handles made for the arguments are let go after it, output is written
		call(fn, ps, r, args, pre) {
			if (dead) throw new Error(`fledge: the program has ended (exit code ${dead.code})`);
			const tmp = [];
			X().fledge_js_enter?.(); // a library
			try {
				const a = ps.map((t, i) => F.in(t, args[i], tmp));
				return F.out(r, fn(...pre, ...a), false);
			} catch (e) {
				if (e instanceof Exit) {
					dead = e;
					throw new Error(`fledge: the program ended with exit code ${e.code}`);
				}
				throw e;
			} finally {
				tmp.forEach(H.release);
				X().fledge_js_flush();
				X().fledge_js_leave?.();
			}
		},
		// a Fledge function value (a pointer to its code and captures) as a JavaScript function, one per value
		fns: new Map(),
		fn(f, ps, r) {
			if (f === 0) return null;
			let g = F.fns.get(f);
			if (!g) {
				g = (...args) => F.call((table ??= X().__indirect_function_table).get(u32(f)), ps, r, args, [f]);
				F.fns.set(f, g);
			}
			return g;
		},
	};
	let dead = null, table = null;
	const builtins = {
		fledge_js_release: p => H.release(p),
		fledge_js_keep: p => H.put(H.get(p)),
		fledge_js_memory: (p, n) => H.put(new Uint8Array(memory.buffer, p >>> 0, n)),
	};
	/*FLEDGE_JS_IMPORTS*/
