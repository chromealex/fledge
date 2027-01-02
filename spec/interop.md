# JavaScript interop

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

For `fledge build --target wasm32-browser` (spec/wasm.md) and, as part of a program of C or C++, for libraries of
`--target wasm32-emscripten` (below).

## Calling JavaScript

`link "x.js"` names an ES module next to the file. Each `extern fn` whose C name the module exports
(`export function f`, `export const f =`) becomes a JavaScript call; the build copies the module next to the .mjs.

```
link "dom.js"                                  // export const set_text = (id, s) => { ... }
extern fn set_text(id: str, s: str) = "set_text"
extern fn now() -> f64 = "now"
```

| Fledge | JavaScript gets | JavaScript gives back |
|---|---|---|
| `int`, `u8`...`u32`, `f32`, `f64` | a number | a number |
| `long`, `u64` | a number (exact below 2^53) | a number or BigInt |
| `bool` | a boolean | anything, as `!!x` |
| `str` | a string | a string, copied into Fledge |
| `[T]` of numbers | a typed array over the items, no copy; writes reach Fledge | - |
| `[ptr]` | an array of the objects | - |
| `ptr` | the object of the handle; 0 is undefined | any value, kept as a new handle |
| `fn(A) -> R` | a function; calling it runs Fledge code | - |

A number that JavaScript gives is cut to the bits of its type, as in C: 300 is 44 in a `u8`. One JavaScript function
has one signature: to call it with other types, export it under a second name.
A typed array and the objects are valid only during the call, and only until JavaScript calls Fledge code: that may
move the memory, and the typed array is then empty. A JavaScript function made from a Fledge function
value may be kept and called later (event handlers, timers, promises); the value and what it holds stay alive.

## Handles

A `ptr` from JavaScript is a handle in a table of the glue. It stays until `js.release(p)`; `js.keep(p)` gives a
second handle. The handles that a callback gets are let go when it returns: `js.keep` the ones to keep. A `ptr`
that Fledge returns to JavaScript stays Fledge's. `use js` (fledge spec js) reads and calls objects.

## Calling Fledge

`@export fn` (or `@export(js_name) fn`) makes a function callable from JavaScript, with the conversions above
the other way round (a `[T]` argument is copied into a new Fledge array, a `[T]` result into a typed array):

```
@export
fn score(name: str, hits: [f64]) -> f64 { ... }
```

```js
import { start } from "./game.mjs";
const { code, exports } = await start(["arg"], { stdout: t => log(t) });
exports.score("ana", [1, 2.5]);
```

`start` runs `main` and gives its exit code and the exported functions; the instance stays after `main` returns.
`run(args, opts)` of spec/wasm.md gives only the code. A runtime error stops the program: later calls throw.

## Async

No blocking waits: `main` returns, and work goes on in callbacks. `js.then(p, ok, err)` for promises,
`js.frames(f)` for animation frames, `js.later(ms, f)` for timers.

## Libraries for Emscripten

```
fledge build --release --lib static --target wasm32-emscripten gfx.fdg -o gfx.c    # gfx.c, gfx.h and gfx.js
emcc main.c gfx.c --js-library gfx.js -o game.html
```

The C of the library (spec/export.md), its header, and one file with the JavaScript of its `link` lines and standard
modules, `js`, `webgl` and `webgpu` among them, and only the functions that the C calls. A program can link several
such libraries: each has its own names (from the file name, or `--prefix`) and its own table of handles, so a handle of
one means nothing in another. `use gl` works there too. Not in an exported function, that is from a promise, a timer or a
frame, a Fledge function value runs like one that C keeps: a runtime error in it ends the program, and `NAME_keep()`
after making it keeps it alive (spec/export.md, Memory). A linked .js file cannot `import` others.

The stack of emcc has 64 KB, and a Fledge function may keep work arrays of up to 32 KB there (spec/memory.md): with such
arrays give it more, as in `-sSTACK_SIZE=1MB`.

## Browser APIs

`use webgl` (WebGL 2) and `use webgpu` are generated from the WebIDL of their specifications by tools/webidl.py
(vendor/webidl). examples/web has a triangle for each, with shaders from `fledge shader`; tests/js.sh draws them
in headless Chromium and checks pixels.

## Limits

- Texts and arrays that JavaScript gives to callbacks and exports are made in Fledge memory that is freed only at
  the end; a long-running page that calls back with many large texts grows.
- No struct, map, enum or optional types across the boundary: pass handles or JSON (`js.parse`, `js.stringify`).
- `fledge run`, `test` and native builds stop with FDG0017 on a program that links JavaScript.
