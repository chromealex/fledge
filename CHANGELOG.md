# Changelog

Fledge follows semantic versioning from 1.0 on: features marked stable in SPEC.md and spec/*.md do not change
before 2.0. Features marked experimental may still change in 1.x.

## [1.0.0] - unreleased

The first stable release. Everything below is new since 0.5; earlier versions are summarised at the end.

### Language

- Fixed: a `?` inside a larger expression in a `lock` block returned without unlocking the mutex.

### Install

- Prebuilt archives for macOS (arm64, x64), Linux (x64, arm64; glibc 2.34 or newer) and Windows x64 (10 or newer), each with a
  SHA-256 checksum. `fledge` is one file: the runtime, the standard modules and the spec pages are inside it.
- `install.sh` (`curl -fsSL .../install.sh | sh`) and `install.ps1` (`irm .../install.ps1 | iex`) download a release,
  check its checksum and install to `~/.fledge/bin`; `--prefix` and `--version` choose another folder or release.
- A Homebrew formula (packaging/homebrew/fledge.rb).
- `fledge --version` (`-V`) prints the version and the commit it was built from.

### Language

- Optional values `T?` and results `T!` / `T!E`: `none`, `if let`, `??`, `?`, `fail`; an unhandled error is FDG1018.
- Breaking: a leading `_` in a name means nothing, everything in a file is public. Code in a folder `internal` is
  private to its module or package (FDG0029, `fledge spec packages`): move what `_` kept private there. The C functions and
  C pointers of the standard modules are no longer open to programs; use the documented functions.
- Generic functions and structs, compiled once per type they are used with.
- Function values: `fn` types, named functions and inline functions with captured values.
- Slices `a[i..j]` of arrays and strings; `insert`, `remove(a, i)` and `find` on arrays.
- Strings as in C#: plain `"..."` keeps braces as they are, `$"n = {n}"` puts values in, `@"..."` is verbatim,
  `$@"..."` both. FDG2002 warns about `{name}` in a plain string when `name` is in scope.
- `f32` is a full type next to `f64`; `float` means f32 and `double` f64. Short synonyms for integer types
  (`byte`, `short`, `uint`, `ulong`, `i32`, `i64`, ...).
- Value structs and value enums: small structs, `T?`, `T!E` and enums of numbers are passed and stored without boxes.
- Built-in `vec2`..`vec4` and `mat2`..`mat4` with operators, the same on the CPU and in shaders.
- Threads: `parallel`, `spawn`, channels, `mutex` and `atomic`, in every mode (spec/concurrency.md).
- Programs of several files with `use`; a program file that hides a standard module warns (FDG2001).
- Shorter code: `x++` and `x--`, grouped names `a, b: long`, field shorthand `P { x, y }`; `fledge fmt` writes
  binary operators without blanks (`x=a+b*2`).
- FDG2005 warns when a loop with literal bounds takes an `int` sum past 32 bits (fix: `: long`).
- Experimental (spec/stability.md): module-level `var` and `let` (spec/globals.md); conditional compilation with
  `target.os`, `target.arch`, `feature("x")` and a top-level `if` (spec/conditional.md); contracts `requires`,
  `ensures` and `invariant` with FDG1028, and FDG0024 when one certainly fails (spec/contracts.md); capabilities: `allow net:HOST, read:./data` lines,
  `--allow` and `fledge_allow`, FDG0018 and FDG1027 (spec/permissions.md).

### Performance and size (claude/final-tuning)

- Built programs drop runtime code they do not use (`-dead_strip`, `--gc-sections`): hello world and fib are about
  52 KB instead of 180 KB, a program with regex 105 KB instead of 216 KB.
- Release builds keep the runtime as a clang precompiled header in the build cache, and the compiler's version:
  a rebuild after a change is about twice as fast. The first build of a program is as fast as before.
- `regex`: groups by a bounded backtracker, search from an inner literal: captures 2x, replace 2.5x faster.
- `terminal`: `progress` and `strip` in C: progress 5x, style 1.3x faster.
- `math.sin` and `math.cos` are pure for the C compiler (computed once for equal calls): trig 1.4x faster in
  release builds, with the same bits in every mode.
- Calls of C functions with `str` parameters: one call to copy each text (`fledge run`: 23 -> 9 ns a call).
- The arena of a thread is one thread-local struct (fewer lookups of thread-local variables on macOS).
- `link "z"` and other libraries in usual places no longer run pkg-config before `fledge run`: 70 ms less start-up.
- `image`: PNG reading inflates with the system's zlib (2x faster), JPEG decoding uses stb's NEON code on ARM64
  (1.3x faster), and PNG files are written by Fledge's own encoder: 5 times as fast as before.
  **PNG files are about 10% larger than before** (29.8 MB instead of 27.8 MB for a 4000 x 3000 photo), as with
  the default of Rust's `image` crate, which makes the same trade.

### Standard modules

`use NAME` loads a module built into the compiler; `fledge spec NAME` prints its page.

- Core: math, random, time, encoding, unicode, collections (Set, Deque, Heap, SortedMap, Counter, LRU), vector.
- Text and data: json (read into and write any struct), csv (files of any size), regex (linear time), url, html,
  config (TOML and .env), log, cli (options and generated `--help`).
- System: fs, process, terminal, c (call C libraries with `extern fn` and `link`).
- `fs.write` and `fs.append` return a failed write as an error value (`write_file` still stops the program).
- Experimental: reflect (type ids, field lists, binary encode and decode), prop (property tests with `prop.any(T)`,
  shrinking, `fledge test --seed` and `--cases`), Vulkan 1.0-1.3 bindings generated from vk.xml,
  and Objective-C on macOS (`objc`): objects (`objc.id`) released by the region that took them, blocks, classes, and
  generated bindings of Apple frameworks (examples/metal).
- Data stores and archives: sqlite, postgres, zip, crypto.
- Network: http client and server (strict parser, timeouts, TLS), websocket, mail, jobs.
- llm: Anthropic Messages API and OpenAI-compatible chat, with tools, streaming and JSON output.
- Media: image (PNG and more, resize, crop), audio, window (offscreen and SDL2).

### Performance and size

- Built programs drop runtime code they do not use (`-dead_strip`, `--gc-sections`): hello world and fib are about
  52 KB instead of 180 KB, a program with regex 105 KB instead of 216 KB.
- Release builds keep the runtime as a clang precompiled header in the build cache, and the compiler's version:
  a rebuild after a change is about twice as fast. The first build of a program is as fast as before.
- `regex`: groups by a bounded backtracker, search from an inner literal: captures 2x, replace 2.5x faster.
- `json.write` and `json.pretty` build their text in blocks in C, with less memory than before.
- `json.read` and `json.parse` check and convert each number once instead of three times, and look through texts
  8 bytes at a time.
- `terminal`: `progress` and `strip` in C: progress 5x, style 1.3x faster.
- `math.sin` and `math.cos` are pure for the C compiler (computed once for equal calls): trig 1.4x faster in
  release builds, with the same bits in every mode.
- Calls of C functions with `str` parameters: one call to copy each text (`fledge run`: 23 -> 9 ns a call).
- The arena of a thread is one thread-local struct (fewer lookups of thread-local variables on macOS).
- `link "z"` and other libraries in usual places no longer run pkg-config before `fledge run`: 70 ms less start-up.
- `image`: PNG reading inflates with the system's zlib (2x faster), JPEG decoding uses stb's NEON code on ARM64
  (1.3x faster). PNG and JPEG files are decoded straight into the pixels of the image, without a second copy, and
  JPEG files are written about 2 times as fast.
- `image`: PNG files are written by Fledge's own encoder. Short trials on the picture decide whether it looks for
  repeated parts. Photos are written 4 to 10 times as fast as with zlib at level 2, text and user interfaces 2 times,
  and a noisy picture with stripes 2 times. Files were at most 1.15 times as large in our tests, often smaller
  (bench/modules/README.md).
- `crypto.sha256` uses the SHA instructions of ARM64 and x86-64, and hashing copies nothing. `crypto.encrypt`
  and `decrypt` copy each box once, not three times.
- `random.f64()` gives **other values for the same seed** than before: it now takes the xoshiro256+ output that
  the generator's authors advise for doubles. `random.int`, `bits`, `pick` and `shuffle` are unchanged.
- `config`: quoted texts without escapes are read in one piece; `config.parse_env` of 200,000 variables took
  650 MB, now about 30. `unicode.codes` makes its array once, in the right size.
  (bench/modules/README.md). Pictures without transparency are written as RGB, without alpha: photos are about 14%
  smaller, and `read` gives the same pixels as before.
- `image.read` and `audio.read` read from pipes too (`/dev/stdin`, a named pipe), with the same results as from a file.

### Tools

- Editor support: `fledge lsp`, a language server (diagnostics, go to definition, hover with types, fixes as code
  actions, format on save), a VS Code extension (editors/vscode) and a TextMate grammar for other editors
  (editors/textmate); see spec/editors.md.
- Shorter output for agents: `fledge test` lists only failing tests (`--all` lists every one), errors name their
  file only when it is not the main file, repeated errors are folded.
- Questions about a program, answered in short JSON (experimental, `fledge spec agents`): `fledge context`, `query`, `api`,
  `impact`, `verify`, `fix --preview`, `spec --json`; `fledge mcp` serves them to agents, reading only unless allowed more.
- `fledge fix` no longer changes files of fetched packages.
- `fledge run --interpret` and `test --interpret`: a bytecode interpreter that makes no machine code; also for
  `eval`, `repl` and `watch`.
- `fledge eval`, `fledge repl` and `fledge watch`.
- `fledge fmt`: one tab per block level; `--check` lists unformatted files.
- `fledge fix --migrate-float` rewrites code written for the old 64-bit `float`.
- `fledge shader`: GPU code (MSL, WGSL, SPIR-V, HLSL) from `@vertex`, `@fragment` and `@compute` functions.
- `fledge build --release --emit-c FILE` keeps the generated C; `--native` targets this processor only.
- libfledge: embed the compiler in a C program (include/fledge.h, spec/embedding.md).
- `fledge FILE` runs a file, so `#!/usr/bin/env fledge` scripts work.
- Packages from git (experimental): `fledge add`, `remove`, `update`, `fetch`, `vendor`, `hash`, `publish`, `yank`,
  `search`; fledge.toml and fledge.lock (spec/packages.md).
  Their checks are much stricter than in earlier versions, with the codes FDG0025 to FDG0027: update before you use packages.
  A package names in `capabilities` what its code does outside itself (files, network, programs, C); code that does
  more does not compile (FDG0028).
- Debugging (experimental): `fledge build -g` for lldb and gdb with formatters for Fledge values, `--trace` lists
  the calls that led to a runtime error, `fledge dap` and a VS Code debugger (spec/debugging.md).

### Speed and memory

- Release programs are smaller: one that starts no threads gets a runtime without thread-local state and locks, code
  for rare cases is in the program only when it can run, and local names are left out (fib on macOS: 206 to 34 KB).
- Big arrays and texts grow in place on macOS, without a copy and without twice the memory for a moment.
- `fledge run` and `fledge build` compile only the functions that the program can reach.
- Channels take no lock to send and receive, and threads that wait for one look for a moment before they sleep. A
  pipeline of 28 threads that pass single numbers is several times faster; waiting threads still use no CPU.
- `sum` of an integer array with more than 2 million items uses all cores in programs that use threads.
- Small local arrays of numbers with a constant length (`array(8, 0.0)`, `[1, 2, 3]`, `range(0, 16)`) that stay in
  their function live on the stack in release builds, without bounds checks for constant indices, and loops over
  several of them use vector instructions (mandelbrot with eight points at a time: 2.7x faster).
- Loops in `parallel` bodies read the length and address of a captured array once; int variables that are never
  negative are found in loops too, so more overflow checks go away and divisions by constants are cheaper.
- Release builds compile their C in parallel units and cache object files; rebuilding after a small change is quick.
- Small functions of standard modules are inlined in all backends.
- Loops that store into older data free what they do not keep, in both backends; long texts and file buffers are
  freed with their region (spec/memory.md).
- A value replaced in long-lived data (`m[k] = v` in a loop) is freed when the loop made it.
- Vector code (NEON, SSE2, AVX2) for text search, base64, hex and regex prefilters; `FLEDGE_NO_ASM=1` turns it off.
- Built programs drop runtime code they do not use (`-dead_strip`, `--gc-sections`): hello world and fib are about
  52 KB instead of 180 KB, a program with regex 105 KB instead of 216 KB.
- Release builds keep the runtime as a clang precompiled header in the build cache, with the compiler's version:
  a rebuild after a change is about twice as fast.
- regex: groups by a bounded backtracker and search from an inner literal (captures 2x, replace 2.5x faster).
- terminal: `progress` and `strip` in C (progress 5x faster); `math.sin` and `math.cos` are computed once for
  equal calls in release builds (trig 1.4x faster), with the same bits in every mode.
- Calls of C functions with `str` parameters copy each text once (`fledge run`: 23 -> 9 ns a call); `link` of a
  library in a usual place no longer runs pkg-config (70 ms less start-up).
- image: PNG is read with the system's zlib (2x faster), JPEG decoding uses NEON on ARM64 (1.3x faster), and PNG is
  written by Fledge's own encoder, 5 times as fast as before. **PNG files are larger**: by 7% for a
  4000 x 3000 picture with noise (29.8 MB instead of 27.8), by 32% for one with repeated patterns (29.3 instead of
  22.2), the same kind of trade as the default of Rust's `image` crate.
- Many smaller gains in the fast backend, the runtime (strings, sorting, hashing) and the interpreter.

### Platforms

- Windows x64 with MinGW-w64: runtime, JIT, fast and release builds, the test suite in CI.
- http, websocket, mail and llm on Windows (Winsock 2 and WSAPoll, libcurl and OpenSSL DLLs); `fledge lsp` with
  Windows paths.
- Linux arm64 and macOS arm64 next to Linux x86-64; CI runs the whole suite on all four on every push.

### Fixes

- Release builds call sin and cos by their own names, so results match `fledge run` on macOS.
- `audio.mix` gave different last bits in `run` and `build --release` on ARM64: the C of the standard modules was built
  with fused multiply-add in one and without it in the other. Now `a * b + c` has two roundings everywhere.
- The http server no longer stalls on a large upload after a large answer.
- Image decoding on Linux x86-64 read the size too early.
- Many fixes found by the differential fuzzer (JIT, release C, bytecode interpreter must agree) and by the http and
  websocket fuzzers under ASan and UBSan.
- Programs that send some struct types through `spawn`, channels or a `mutex` no longer end with a false FDG1009 in
  `run` and `build`: the runtime read the layout of the type past its end.
- An f32 `const` rounds after each operation, as the same expression does at run time: `16777216.0+1.0+1.0` is
  16777216.0 in both.
- `encoding.f64_bits`, `f32_bits`, `f64_le` and the like, and `reflect`, write every NaN with the same bytes; the sign
  could differ between `run` and `build --release`.
- Jobs of a `graph` that change an array under another name (`let w = [pos]`, a function that returns its argument)
  run in order with the other jobs that use it; a job that uses a global variable is FDG0012.
- A function value given to another thread (`spawn f()`, `http` and `websocket` handlers, `jobs`) takes a copy of what
  it captured with it. Before, it used the memory of the function that made it, also after that had returned.
  A change that the copy would hide is FDG0012: the function changes captured data or a global variable, or the data
  of a handler or timer changes after it was given away. Use a `mutex` or an `atomic`.
- An `http.Stream`, a `websocket.Socket` and the file of `log` may be used and closed by several tasks at once.
- Arrays over 4 KB and maps that a loop gets from a call, a field, a channel or a `lock` and then grows no longer stop
  the program when a task, a part of parallel code or a request ends. A `return` from such a loop frees what it left.
- A loop around a `parallel for` that stores texts, arrays or structs into its slots keeps them: a later round could
  overwrite them.
- Function values that call each other through an array, a map or a struct compile again when the program also starts a
  task with a function value, and other data of the same type no longer makes a global `let` unreadable for tasks.
- `main` may wait on a channel for what a `websocket` or `http` handler will send: with `websocket` this was FDG1020
  (deadlock) until somebody connected.
- Threads that end (of each `websocket` connection, of an `http` server that stops, of tasks) give back all their
  memory; a `websocket` server grew by about 17 KB per connection.
- Windows: the same source gives the same `.exe`, without the time of the build.
  of a handler or timer changes after it was given away. Use a `mutex` or an `atomic`. A module-level `let` that nothing in
  the program changes may be read.

### Upgrading from 0.5

- `float` used to be 64-bit: run `fledge fix --migrate-float FILE` (it rewrites `float` to `f64`), except in shader
  and vector code that should be f32.
- `{` and `}` in plain strings are now literal: drop doubled braces; use `$"..."` where you interpolate.
- `fledge fmt` indents with tabs; run it once over your files.

## Earlier versions

- 0.5: 32-bit `int` with overflow checks, `long`, `u64`, `i128`, `u128`, small storage types; regions instead of a
  collector; programs of several files; macOS arm64.
- 0.4: enums with values and `match`.
- 0.3: inline functions, `filter`, `map`, `sum`, `count`; compound bit assignment.
- 0.2: maps, sorting, constants, characters, loops over arrays, string functions.
- 0.1: the compiler (Cranelift and C backends), the language reference, tests and benchmarks.
