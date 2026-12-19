# objc: Objective-C on macOS and iOS

EXPERIMENTAL. For Apple frameworks (Metal, AppKit), on arm64 and x86-64. `tools/objc_bindgen.py` writes bindings of
whole frameworks from the SDK headers (`examples/metal/`).

An object is an `objc.id`. Its region (spec/memory.md) releases it: at the end of the function or loop round that
took it, or when the field that keeps it is overwritten. Programs call no retain, release or autorelease pool.
An `objc.id` may go to another thread, which gets a reference of its own. Whether both may use the object at the same
time is up to the framework: Apple's docs say it for each class (most of AppKit belongs to the main thread).

| Call | Result |
|---|---|
| `cls(name)`, `sel(name)`, `protocol(name)` | class, selector, protocol; nil if missing |
| `send(o, name)`, `send1(o, name, a)` | a message with no or one object argument, object result |
| `new(class)`, `nil()`, `is_nil(o)` | `[[C alloc] init]`; nil |
| `nsstr(s)`, `text(o)`, `describe(o)` | NSString of a str; its text; `description` |
| `is_a(o, class)`, `key(o)` | `isKindOfClass:`; the address as a long |
| `subclass(base, name, protocols)` | `objc.id!`: a new class; then `method`s, then `register(c)` |
| `method(c, name, types, block)` | adds a method; the block's function gets self, then the arguments |
| `block(f)`, `block1(f)` ... `block2_bool(f)`, `block1_id(f)` | a block calling f: `fn()`, `fn(objc.id)` ... |
| `struct_f64x2/x4(out, o, sel, a, b)`, `struct_u64x2/x3/x4/x6(...)` | a message whose result is a struct |

Other messages: `extern fn` of `objc_msgSend`, one per signature. C gives a `ptr`; say who owns it:

- `objc.own(p)`: the result is +1 (methods named alloc, new, copy, mutableCopy, init; C functions with Create, Copy);
- `objc.take(p)`: any other object; the region takes its own reference;
- `objc.borrow(p)`: something else keeps it alive. `objc.raw(o)`: the pointer, valid while `o` is held.

```
use objc

extern fn at(o: objc.id, s: ptr, i: long) -> ptr = "objc_msgSend"

fn main() {
	let a = objc.send(objc.cls("NSMutableArray"), "array")
	objc.send1(a, "addObject:", objc.nsstr("hi"))
	print(objc.text(objc.take(at(a, objc.sel("objectAtIndex:"), 0))))
}
```

Callbacks (blocks, methods): objects they get are lent, and kept if stored. What a callback stores stays until the
program ends; take objects in a function that returns none, so they go each time. The function value must live while
it can be called: a named function, or one made in `main`. A block of another type:
`extern fn my_block(f: fn(objc.id, long)) -> ptr = "fdg_objc_block"`, then `objc.take(my_block(f))`. Cycles of objects leak, as under ARC.

Limits: no exceptions, no variadic messages; structs by value only through the generator; `--interpret` makes no
blocks or classes. `retain`, `release`, `pool`, `drain` are for raw pointers.
