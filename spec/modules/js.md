# js: JavaScript objects

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

For programs built with `fledge build --target wasm32-browser` (spec/interop.md); other builds stop with
FDG0017. A `ptr` is a handle of a JavaScript value; 0 (`c.null()`) is null and undefined. Handles stay until
`js.release(p)`; the handles that a callback gets are let go when it returns (`js.keep(p)` makes one that stays).

| Call | Result |
|---|---|
| `global(name)` | `globalThis[name]` |
| `get(o, k)`, `get_num`, `get_str`, `get_bool` | `o[k]` as a handle, f64, str, bool |
| `set(o, k, v)`, `set_num`, `set_str`, `set_bool` | `o[k] = v` |
| `call(o, m, args)`, `call0(o, m)`, `call1(o, m, a)` | `o[m](...args)`; args is a `[ptr]` |
| `construct(c, args)`, `apply(f, args)` | `new c(...args)`, `f(...args)` |
| `from_num(x)`, `from_str(s)`, `from_bool(b)` | a handle of the value |
| `to_num(p)`, `to_str(p)`, `to_bool(p)` | the value of a handle |
| `type_of(p)`, `instance_of(p, class)` | `typeof p`; `p instanceof globalThis[class]` |
| `length(p)`, `at(p, i)`, `new_array()`, `new_object()`, `list(items)` | `p.length`, `p[i]`, `[]`, `{}`, an array of `[ptr]` |
| `parse(s)`, `stringify(p)` | JSON |
| `func(params, body)` | `new Function(...)` |
| `callback(f: fn(ptr))` | a JS function that calls f with a handle of its arguments array |
| `then(p, ok, err)` | `p.then(ok, err)` for a promise |
| `frames(f: fn(f64) -> bool)` | f(ms) on each animation frame while it returns true |
| `later(ms, f)` | `setTimeout(f, ms)` |
| `f32s(a)`, `f64s`, `i32s`, `u16s`, `u8s` | a typed array, a copy of a |
| `read_f32s(p, into)`, `read_u8s` | copies a typed array into a Fledge array; gives the count |
| `memory(p, n)` | a Uint8Array over the n bytes of C memory at p (`c.alloc`, or what C gave), not a copy; use it at once: it is no longer valid when memory grows |
| `log(s)`, `release(p)`, `keep(p)` | `console.log`; let a handle go; a second handle |

```
use js

fn main() {
	let doc = js.global("document")
	let el = js.call(doc, "getElementById", [js.from_str("out")])
	js.set_str(el, "textContent", "hello from Fledge")
	js.frames(t => t<1000.0)
}
```
