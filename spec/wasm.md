# WebAssembly

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

```
fledge build --target wasm32-wasi file.fdg      # file.wasm, a WASI command: wasmtime file.wasm ARGS
fledge build --target wasm32-browser file.fdg   # file.wasm and file.mjs, which runs it in a page or in node
```

Both compile the C of `build --release` with the clang of wasi-sdk against wasi-libc, at -O3.
Get wasi-sdk 26 or later from its GitHub releases (github.com/WebAssembly/wasi-sdk), unpack it, and set
`WASI_SDK_PATH` to its folder; /opt/wasi-sdk and ~/.local/share/wasi-sdk-* are found without it. `-o` names the .wasm file,
`--emit-c C` keeps the C; a library that is built with it may have `spawn`, for the C to be compiled elsewhere with threads. `wasm32-wasip1` is another name for `wasm32-wasi`, `wasm32-unknown` for `wasm32-browser`.
`--target wasm32-emscripten --lib static` writes the C and the JavaScript of a library for emcc (spec/interop.md).
Hello world is 15 KB (6 KB gzipped).

## The browser

```js
import { run } from "./file.mjs";
const code = await run(["arg"], { stdout: t => out.textContent += t, stderr: t => console.warn(t), stdin: "text" });
```

`run` gives the exit code. Without callbacks, lines go to the console. `node file.mjs ARGS` runs it too.
The glue gives arguments, output, stdin, clocks and random numbers; there are no files and no environment.
`opts.wasm` may be a URL, bytes or a `WebAssembly.Module` instead of `file.wasm` next to the glue.
`wasm32-wasi` modules use standard wasm exceptions (wasmtime 47 or later, or 37 with `-W exceptions`; node 22);
`wasm32-browser` ones the older exceptions that every browser runs.

## What differs

- One thread. `parallel` runs its parts one after the other, with the same results. `spawn` is a compile error.
- No signals: a stack overflow is a trap of the engine (exit code 134 or the like), not FDG1009.
- Pointers have 32 bits, so 4 GB of memory at most. In `extern fn`, C `long` and `size_t` have 32 bits:
  declare `strlen` as `-> int`, not `-> long`.
- Files only in folders the engine gives (`wasmtime --dir /tmp file.wasm`); there is no `/dev/null`.
- Math functions come from wasi-libc (musl): `sinf` and a few others may differ in the last bit.

## Not supported

FDG0017 names what a program needs that wasm32 lacks: `spawn`, `link` of a library (a C file of `link` is
compiled for wasm), and the modules `http`, `websocket`, `mail`, `llm` (sockets), `jobs`, `process` (processes,
signals), `terminal`, `audio`, `window`, `image`, `zip`, `sqlite`, `postgres`, `crypto`, `vk`, `gl` (native libraries).
All other modules work: `fs` (in given folders), `json`, `csv`, `regex`, `time`, `random`, `math`, `cli`,
`log`, `config`, `encoding`, `unicode`, `url`, `html`, `collections`, `vector`, `c`.

JavaScript from Fledge and Fledge from JavaScript (`link "x.js"`, `@export fn`, `use js`, `use webgl`, `use webgpu`): spec/interop.md (`fledge spec interop`).

tests/wasm.sh runs the files of tests/ok with wasmtime and node and lists what it leaves out.

## The playground

The website's playground (/play, tools/play) is the interpreter of `fledge run --interpret`, built for wasm32-wasip1
and run in a Web Worker: it has the limits above, no `extern fn` or `link`, no files and no standard input.
