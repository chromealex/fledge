# objc: Objective-C on macOS and iOS

EXPERIMENTAL. For Apple frameworks (Metal, AppKit, UIKit, QuartzCore). Messages are `extern fn` of `objc_msgSend`,
one per signature; `tools/objc_bindgen.py` writes them for whole frameworks from the SDK headers.

```text
extern fn msg_long(o: ptr, s: ptr, a: long) -> long = "objc_msgSend"
let n = msg_long(obj, objc.sel("twice:"), 21)
```

| Call | Result |
|---|---|
| `cls(name)`, `sel(name)`, `protocol(name)` | class, selector, protocol; null if missing |
| `send(o, name)`, `send1(o, name, a)` | a message with no or one object argument, object result |
| `new(class)` | `[[C alloc] init]`, +1 |
| `nsstr(s)`, `text(o)`, `describe(o)` | NSString of a str (autoreleased); its text; `description` |
| `is_a(o, class)`, `key(o)` | `isKindOfClass:`; the address as a long |
| `retain(o)`, `release(o)`, `autorelease(o)` | references |
| `pool()`, `drain(p)` | autorelease pool, around each frame |
| `subclass(base, name, protocols)` | `ptr!`: a new class; then `method`s, then `register(c)` |
| `method(c, name, types, block)` | adds a method; the block's function gets self, then the arguments |
| `block(f)`, `block1(f)` ... `block2_bool(f)` | a block calling f: `fn()`, `fn(ptr)`, `fn(ptr, ptr) -> bool` ... |
| `struct_f64x2/x4(out, o, sel, a, b)`, `struct_u64x2/x3/x4/x6(...)` | a message whose result is a struct |

Ownership is that of Objective-C without ARC: results of `alloc`, `new`, `copy`, `mutableCopy` (and C functions
with Create) are +1 and need `release`; others are autoreleased and live until the pool is drained.

A block of another type: `extern fn my_block(f: fn(ptr, long) -> bool) -> ptr = "fdg_objc_block"`. Its function
value must live while the block can be called: a named function, or one made in `main`. Blocks may run on other
threads (Metal's completion handlers do).

Structs by value (arm64): up to four floats or doubles go as that many `f32`/`f64` arguments; up to 16 bytes of
integers as one or two `long`s; larger structs as an array of their fields (`[u64]`, `[f64]`). The generator does
this; `fledge run --interpret` cannot make blocks or classes.

```
use objc

fn main() {
	let p = objc.pool()
	let a = objc.send(objc.cls("NSMutableArray"), "array")
	objc.send1(a, "addObject:", objc.nsstr("hi"))
	print(objc.describe(a))
	objc.drain(p)
}
```

Generated bindings, a Metal window and an offscreen test: examples/metal/.
