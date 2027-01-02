# Changelog

Fledge follows semantic versioning from 1.0 on: features marked stable in SPEC.md and spec/*.md do not change
before 2.0. In 1.0 that is the core of the language; the standard modules, the command line, the C ABI and the rest
are experimental and may still change in 1.x (`fledge spec stability`).

## [1.0.0] - unreleased

The first stable release. Everything below is new since 0.5; earlier versions are summarised at the end.

### Install

- 1.0 is a git tag: build it from source, with Rust and a C compiler (README.md, Install). There are no prebuilt downloads yet.
- Release archives for macOS (arm64, x64), Linux (x64, arm64; glibc 2.34 or newer) and Windows (x64, arm64; 10 or newer),
  each with a SHA-256 checksum, are built and tested for each version; `tools/dist.sh` packs one. The runtime, the standard modules and the spec pages are inside `fledge`. On macOS and Linux a
  second file, `fledge-interp`, goes to `libexec`: `fledge run --interpret` starts it by itself and so takes less memory.
- EXPERIMENTAL: for C and C++ programs that run Fledge inside them, an archive `fledge-embed-TARGET` with `libfledge.a`,
  `fledge.h`, an example and the command that builds it.
- `install.sh` and `install.ps1` check the checksum of an archive and install it to `~/.fledge/bin` (`--archive FILE`,
  `--prefix DIR`). They download a release, and packaging/homebrew/fledge.rb is a formula, for when one is published.
- `fledge --version` (`-V`) prints the version and the commit it was built from.

### Language

- `for r in q` loops over any struct whose module has `next(q) -> T?`: `sqlite.query`, `postgres.query`,
  `csv.open`, `fs.lines`, `regex.scan` and your own (`fledge spec streams`). Each gives its rows in constant memory, and
  `err(q)` tells an error in the middle from the end. A read error in the middle fails the loop, as `?` does.
  `map`, `filter`, `sum`, `count`, `any` and `all` with a function take a stream too, in one pass and without an array
  of its items.
- The nodes of lists, stacks, queues and trees that live as long as the program are freed one by one in built programs and
  `fledge run`, where the compiler proves that each has one owner (`fledge spec memory`, "Linked structures").
- EXPERIMENTAL: `delete x` frees one struct, array or map by hand, for programs that keep changing linked data (`fledge spec delete`).
  A use after it, or a second `delete`, stops the program with FDG1035 in every mode, and never corrupts memory. A program
  without `delete` costs nothing more.
- `$"{"-"+s}"`: a value in a `$` string may start with a text. `(fn(int) -> int)?` is a function or none.
  `i128(x)` and `u128(x)` take a str, a float and a bool too, as `long(x)` does.
- `fn f() = g()` without a result type is an error (FDG0008) when `g` gives a value, which was dropped without a word: write
  `-> T`, or a body in `{ }` to drop it.
- `for n { }` runs a block n times; `;` separates two short statements on one line (`var a = 0; var b = 0`).
  `fledge fmt` takes away a `;` at the end of a line (spec/short.md).
- Breaking: the field `err` of a `csv.Reader` is now the function `csv.err(r)`, so that a loop over the rows frees
  each row; its text starts with `csv: `. `fledge fix` rewrites `r.err`. The line it
  names counts from the start of the file, also after the first MB.
- Optional values `T?` and results `T!` / `T!E`: `none`, `if let`, `??`, `?`, `fail`; an unhandled error is FDG1018.
- Breaking: a leading `_` in a name means nothing, everything in a file is public. Code in a folder `internal` is
  private to its module or package (FDG0029, `fledge spec packages`): move what `_` kept private there. The C functions and
  C pointers of the standard modules are no longer open to programs; use the documented functions.
- Generic functions and structs, compiled once per type they are used with.
  The error of a `T!E` can be a type parameter (`fn or[T, E](r: T!E, d: T) -> T`), and `[]`, `{}` and `none` as
  arguments take their type from the other arguments or from the result (`let r: int? = first([])`).
- `abs` takes u64 and u128 too, as `num` promises.
- Function values: `fn` types, named functions and inline functions with captured values.
- Slices `a[i..j]` of arrays and strings; `insert`, `remove(a, i)` and `find` on arrays.
- Strings as in C#: plain `"..."` keeps braces as they are, `$"n = {n}"` puts values in, `@"..."` is verbatim,
  `$@"..."` both. FDG2002 warns about `{name}` in a plain string when `name` is in scope.
- `unchecked { }` and `unchecked(x)`: ints wrap and conversions keep the low bits; `checked { }` and `checked(x)`: long,
  u64, i128 and u128 stop on overflow. Indexes and divisions stay checked. Functions, types and modules can no
  longer be called `checked` or `unchecked`. Both modes are experimental in 1.0.
- `f32` is a full type next to `f64`; `float` means f32 and `double` f64. Short synonyms for integer types
  (`byte`, `short`, `uint`, `ulong`, `i32`, `i64`, ...).
- Value structs and value enums: small structs, `T?`, `T!E` and enums of numbers are passed and stored without boxes.
- Experimental module `fixed` provides signed Q16.16 and Q32.32 arithmetic. Results round toward zero and saturate on overflow.
  Q32 has square root, angles in turns, `floor`, `round`, `lerp`, text and `parse32`, with the same bits everywhere.
- Built-in `vec2`..`vec4` and `mat2`..`mat4` with operators, the same on the CPU and in shaders.
- Programs of several files with `use`; a program file that hides a standard module warns (FDG2001).
- A standard module works without its `use` line: `math.sin(x)`. A name of the file's own, and a file of the program,
  come first. `math.sqrt`, `floor`, `abs`, `min` and `max` call the built-ins.
- `int(b)`, `long(b)`, `u64(b)`, `f64(b)` and `f32(b)` of a bool are 1 or 0.
- Shorter code: `x++` and `x--`, grouped names `a, b: long`, field shorthand `P { x, y }`; `fledge fmt` writes
  binary operators without blanks (`x=a+b*2`).
- An index or slice that is out of range in every run that gets to it is a compile error (FDG0030): `f[3]` after
  `if len(f) != 3 { return }`. The message names the length and the line that it comes from.
- FDG2006 warns when the last round of a loop goes past the end: `a[i+1]` in `for i in 0..len(a)`.
- Changed: an index without a lane, as `v[i]` with i = 3 on a vec3, stops the program on the CPU (FDG1001). It used to
  read or set the last lane.
- Fixed: a call in the place of `+=` on a vector or matrix, as `v[next()] += x`, ran twice.
- Fixed: an `invariant` is checked for parameters of a struct from another file too, only in functions that assign to it
  (not in those that read it or pass it on), and structs of one name in two files are kept apart. The message says
  "failed when f returned".
- FDG2005 warns when a loop with literal bounds takes an `int` sum past 32 bits (fix: `: long`).
- Experimental, a preview in 1.0: threads with `parallel`, `spawn`, channels, `mutex`, `atomic`, `freeze`, rings and job
  graphs, in every mode (spec/concurrency.md). The check that no two threads change the same data
  is tested, not proven.
- Fixed: requests of `http` that used transactions of one shared `postgres.Db` got into each other's. A transaction now
  belongs to the handler call, task or `main` that began it, and is rolled back when that ends without `commit`.
- Experimental: operators of your own types, `interface` and `impl` (spec/interfaces.md).
- Module-level `var` and `let` (spec/globals.md).
- What is experimental in 1.0, and what of it may change, is one list: spec/stability.md (`fledge spec stability`).
- Experimental: conditional compilation with
  `target.os`, `target.arch`, `feature("x")` and a top-level `if` (spec/conditional.md); contracts `requires`,
  `ensures` and `invariant` with FDG1028, and FDG0024 when one certainly fails (spec/contracts.md); capabilities: `allow net:HOST, read:./data` lines,
  `--allow` and `fledge_allow`, FDG0018 and FDG1027 (spec/permissions.md).

### Standard modules

`use NAME` loads a module built into the compiler; `fledge spec NAME` prints its page.

- Core: math, random, time, encoding, unicode, collections (Set, Deque, Heap, SortedMap, Counter, LRU), vector.
- Text and data: json (read into and write any struct), csv (files of any size), regex (linear time), url, html,
  config (TOML and .env), log, cli (options and generated `--help`).
- System: fs, process, terminal, c (call C libraries with `extern fn` and `link`).
- `fs.write` and `fs.append` return a failed write as an error value (`write_file` still stops the program).
- `fs.lock(path)`: a file that only one program at a time can have, given back at its end; `fs.unlock(l)`.
- `fs.set_mode(path, mode)`: the permission bits of a file, as `fs.info(path)?.mode` gives them.
- `fs.is_link`, `fs.real`, `fs.link` (hard links), `fs.free_space`, and `fs.sync` for data that has to survive a power cut.
- Experimental: reflect (type ids, field lists, binary encode and decode), prop (property tests with `prop.any(T)`,
  shrinking, `fledge test --seed` and `--cases`), Vulkan 1.0-1.3 bindings generated from vk.xml, OpenGL ES 3.2 and OpenGL 3.3 (`gl`) from gl.xml,
  and Objective-C on macOS (`objc`): objects (`objc.id`) released by the region that took them, blocks, classes, and
  generated bindings of Apple frameworks (examples/metal); inflate (gzip, zlib and deflate in pieces), and for the
  browser js, webgl and webgpu.
- Data stores and archives: sqlite, postgres, zip, crypto.
- Network: http client and server (strict parser, timeouts, TLS), websocket, mail, jobs.
- llm: Anthropic Messages API and OpenAI-compatible chat, with tools, streaming and JSON output.
- Media: image (PNG and more, resize, crop), audio, window (offscreen and SDL2).
- `json`: `v["key"]` is `json.get(v, "key")`, Null for a missing key.
- `sqlite.keep`, `postgres.keep`, `http.keep`: what a handler, task or part of `parallel` opens is closed when that work
  ends, unless it is kept.
- Breaking: what was taken without a word is an error now: in TOML a number with a 0 in front (`0755`), `1__0`, `5.` and a
  second `[table]` line for the same table; in JSON a number that is too large for an `f32`; in `zip.extract` an entry that
  would replace the archive itself. `push`, `pop`, `sort` and the like of a named value in `requires`, `ensures` and
  `invariant` do not compile. In a program with `allow` lines, `snap` needs `write` to write a snapshot.

### Packages of algorithms

Experimental, written in Fledge alone and without capabilities, in packages/ of the repository (not in the index yet):
grid, noise, graphs, geometry (also cuts and breaks meshes), spatial, planning, sampling, gametree, linear (vectors, quaternions and matrices of `fixed.Q32`), and navigation (ways on grids, meshes, in three dimensions, between round obstacles and over planets; several agents, crowds and flocks).
Also bignum (numbers without a limit), glyphs (fonts), zstd, decimate (levels of detail of a mesh), unwrap (lays meshes flat for light maps), and atlas (places pictures on the pages of a texture atlas).
Also text_direction (right-to-left text, Arabic letters that join), digests (SHA-256 in pieces, CRC-32, base64 of bytes), number_index (a table of numbers that is filled anew without new memory) and short_float (nine digits of an f32, as C writes them).
The package geometry also joins and cuts solid bodies, rounds their edges, and has curves, sweeps, SVG outlines and their triangles.
And box3d: rigid bodies in 3D, a port of Box3D by Erin Catto (MIT, its licence is in the folder).
`fledge add https://github.com/chromealex/fledge --path packages/grid` installs one.

### Tools

- Editor support: `fledge lsp`, a language server (diagnostics, go to definition, hover with types, fixes as code
  actions, format on save), a VS Code extension (editors/vscode; also runs the debugger) and a TextMate grammar for other editors
  (editors/textmate); see spec/editors.md.
- Shorter output for agents: `fledge test` lists only failing tests (`--all` lists every one), errors name their
  file only when it is not the main file, repeated errors are folded.
- Questions about a program, answered in short JSON (experimental, `fledge spec agents`): `fledge context`, `query`, `api`,
  `impact`, `verify`, `fix --preview`, `spec --json`; `fledge mcp` serves them to agents, reading only unless allowed more.
- `fledge query dependencies` and MCP list the names a definition uses, nearest first, with the shortest distance to each.
- `fledge rename NAME NEW` renames a definition and its uses in all files and checks the result before `--write` saves it;
  a function of an interface goes with those of its `impl`s. `fledge query type FILE:LINE:COL` gives the type of what
  stands there and where it is defined. Both are tools of `fledge mcp` too.
- `fledge fix` no longer changes files of fetched packages.
- Experimental: `fledge init` starts a program (fledge.toml, main.fdg with a test, .gitignore, AGENTS.md); `fledge doctor` tells what
  this machine has for Fledge and what is missing; `fledge completion bash|zsh|fish|powershell`.
- Experimental: `fledge test --filter TEXT`, `--in FILE` and `--list`; `--coverage` lists the lines that did not run, `--lcov OUT`
  writes them for coverage tools.
- Experimental: `fledge profile` runs a program and tells where its processor time went, by function and line, with
  files for speedscope.app (`-o x.json`), Perfetto and the Chrome trace viewer (`-o x.trace.json`) and flame graphs
  (spec/profile.md).
- `fledge run --interpret` and `test --interpret`: a bytecode interpreter that makes no machine code; also for
  `eval`, `repl` and `watch`.
- `fledge eval`, `fledge repl` and `fledge watch`.
- A command that does not exist, or one without its file, is named below the help.
- `fledge fmt`: one tab per block level; `--check` lists unformatted files.
- `fledge fix --migrate-float` rewrites code written for the old 64-bit `float`.
- `fledge shader`: GPU code (MSL, WGSL, SPIR-V, HLSL) from `@vertex`, `@fragment` and `@compute` functions.
- Changed: `fledge check` refuses some shaders that it used to pass, because the GPU ran them wrongly or not at all (FDG0013):
  - In functions of other files, which `check` did not follow: recursion; types and built-ins that a GPU lacks, as `str`,
    `print` and `len`; `dpdx` and the like outside fragment shaders. There `long` was 32 bits wide, now 64.
  - `sample`, which now takes the mip level from the neighbouring pixels in a fragment shader, where only some pixels
    get to it, or in a function that other stages call too: use `sample_level`.
- Fixed: an `f16` from a vertex to a fragment shader was not interpolated on Metal.
- Functions, constants, structs and entry points of shaders may have the same name in several files.
- Fixed: a shader could not copy a struct of another file, nor use the operators of such a struct.
- `array(N, x)` in shaders takes a `value struct` too.
- Shader helpers can pass storage, workgroup and uniform arrays to other helpers. Uniforms stay read-only.
- EXPERIMENTAL: `fledge_shader` in fledge.h compiles shaders inside a game, for every target, without files and on any
  thread; `tools/shaderlib/build.sh` builds it as a small library of its own, also for iOS, Android and wasm32
  (`fledge spec embedding`).
- EXPERIMENTAL: `fledge shader --target hlsl50` and `hlsl30`, HLSL for Direct3D 11 and Direct3D 9 (FXC, `D3DCompile`).
- EXPERIMENTAL: `@slot(n)` gives a buffer, texture or sampler of an entry point its number, and `fledge shader --resources`
  lists what a host binds, as JSON.
- EXPERIMENTAL: constant tables, `const DISK = [vec2(0.0, 1.0), vec2(0.5, 0.25)]`, in shaders of every target and in all other
  code (`fledge spec globals`).
- EXPERIMENTAL: addresses of buffers in shaders, `buffer_address` with `load_u32` and `load_float` (Metal and SPIR-V), and draws
  encoded by a compute shader, `draw_commands` (Metal).
- Fixed: `x != x` of a float NaN was false in SPIR-V.
- Fixed: `for _ in` in a shader was an error in every target but MSL. `@workgroup(64) a, b: [float]` is one now (FDG0015): the
  attribute was only that of a.
- Shaders: `x >> n` with an int x and a u32 n keeps the sign on the GPU, as on the CPU; it was a shift of a u32.
- Experimental: tables of textures in shaders, `[texture2d; N]` (Metal with argument buffers of tier 2, SPIR-V, HLSL).
- `fledge build --release --emit-c FILE` keeps the generated C; `--native` targets this processor only. `--wide` also makes AVX2 code of loops, which x86-64 programs take where the processor has it.
- `fledge build --release --shared-runtime FILE` puts the runtime and the C of the standard modules in a library next
  to the program (`libfledgert-HASH.dylib` or `.so`), as a JVM or .NET runtime is shared: the program itself stays
  near the size of the same program in C.
- libfledge: embed the compiler in a C program (include/fledge.h, spec/embedding.md).
- `fledge FILE` runs a file, so `#!/usr/bin/env fledge` scripts work.
- Packages from git and from the public package index (experimental): `fledge add`, `remove`, `update`, `fetch`, `vendor`,
  `hash`, `publish`, `yank`, `search`; fledge.toml and fledge.lock (spec/packages.md). These commands of one project take
  turns. A git package with dependencies of an index names that index, and `publish` sends only what git tracks.
  `fledge add URL --path packages/grid` installs a package from a folder of a repository, pinned to a commit.
  `fledge fetch --locked --offline` verifies vendored packages without rewriting the lock file.
  Their checks are much stricter than in earlier versions, with the codes FDG0025 to FDG0027: update before you use packages.
  A package names in `capabilities` what its code does outside itself (files, network, programs, C); code that does
  more does not compile (FDG0028).
- `@export fn` and `fledge build --lib` make a C library and its header from a program (`fledge spec export`). Its C ABI
  (experimental) is version 1: `NAME_abi_version()` returns 1, and a change gets a new number that a host checks.
  Native plugins (experimental): `fledge bind adapter.fdg --plugin api.fdg Iface` loads implementations of an interface
  from shared libraries at run time (provider ABI 1).
- With GCC (computers without clang) programs are a third smaller and build a third faster: the text of runtime errors is
  no longer in every function with a check.
- Calls of `@export fn`s from C cost a half to a third of what they did: about 8 ns, 13 ns with an array parameter,
  1 ns for one of only arithmetic.
- `@c value struct`: a value struct with its fields in the order of C, so arrays of structs that a C++ program already has are read and
  changed in place, whatever their size.
- Libraries: `memory_new`, `memory_use` and `memory_free` give data that C holds, such as an object behind a function value, a
  memory of its own, which any thread may use and free (`fledge spec export`).
  Function values for C take and give arrays.
- Experimental: `--lib static --target wasm32-emscripten` writes a library for a program that emcc builds: C, a header and
  its JavaScript, so that `js`, `webgl` and `webgpu` work in it.
- Experimental: `fledge lint`; `fledge watch --hot`, which replaces functions while the program runs; `fledge bind`, Win32 and COM bindings
  from Windows metadata.
  Exported types of one name from several files get the name of their file in front (`a_Vec3`).
- Debugging (experimental): `fledge build -g` for lldb and gdb with formatters for Fledge values, `--trace` lists
  the calls that led to a runtime error, `fledge dap` and a VS Code debugger (spec/debugging.md).
- A bad memory access, as C code can make, is FDG1033 with its address, no longer a "stack overflow" (FDG1009). It ends
  the whole program at once, also a server, jobs and `fledge test`: run servers under something that restarts them.

### Speed, memory and size

Measurements are in README.md and bench/*/README.md.

- Built programs drop runtime code they do not use (`-dead_strip`, `--gc-sections`): most are less than half as large.
- Release builds keep only the functions that `main` reaches, also of modules that a program uses in part.
- Release builds compile their C in parallel units, cache object files and keep the runtime as a precompiled header:
  rebuilding after a small change is quick.
- Small functions of standard modules are inlined in all backends.
- `long(x)` of a float is one instruction and a comparison in builds for x86-64, with the same results.
- Small loops over `a[i*k+c]` with a literal `k`, and `a[c-i]`, run without a check per item, as those over `a[i+c]` do, and C compilers
  now make vectors of more of both. Small arrays of zeros are made several times as fast.
- Objective-C callbacks no longer retain unused arguments or objects used only for `is_nil` and `key`.
  Hot reload asks for a restart if the callback needs to retain different arguments.
- Loops that store into older data free what they do not keep, in both backends; long texts and file buffers are
  freed with their region (spec/memory.md).
- A value replaced in long-lived data (`m[k] = v` in a loop) is freed when the loop made it.
- Vector code (NEON, SSE2, AVX2) for text search, base64, hex and regex prefilters; `FLEDGE_NO_ASM=1` turns it off.
- `image`: PNG files are written by Fledge's own encoder, several times as fast as before. Short trials on the picture
  decide whether it looks for repeated parts. In our tests files were at most 1.15 times as large as before, often
  smaller. Pictures without transparency are written as RGB, without alpha; `read` gives the same pixels.
- `image`: PNG reading inflates with the system's zlib and JPEG decoding uses NEON on ARM64; both decode straight into the
  pixels of the image. JPEG files are written faster.
- `image.resize` makes the same pixels faster and no longer keeps a copy of the whole picture.
- `window`: a window used on another thread than its own stops the program with an error.
- `image`: the coded data of JPEG files is read by Fledge's own decoder, with the same pixels for whole files. A damaged
  file may now give an error instead of a picture, or the reverse. Frames of Motion JPEG without Huffman tables are read
  with the standard tables; before, they came out grey.
- `audio`: square, saw and triangle tones are made faster, with the same samples.
- Release builds read a number made of bytes that lie side by side, `u64(b[i])|u64(b[i+1])<<8|...`, with one check and one load,
  and `simd` loads and stores in a loop read the length and address of the array once.
- `simd` loads and stores take `int(i)` of a long without a check of its own, and loops that read bytes of a text read its
  length once.
- Breaking: `audio.mix` of a stereo sound into a mono one takes the average of left and right; it took the left one only.
- `image.read` and `audio.read` read from pipes too (`/dev/stdin`, a named pipe), with the same results as from a file.
- `regex`: groups by a bounded backtracker, search from an inner literal.
- `json`: `read` and `parse` check and convert each number once and look through texts 8 bytes at a time; `write` and
  `pretty` build their text in blocks.
- `crypto.sha256` uses the SHA instructions of ARM64 and x86-64; hashing, `encrypt` and `decrypt` copy less.
- `config.parse_env` takes a small part of the memory it took; `unicode.codes` makes its array once, in the right size.
- `terminal`: `progress` and `strip` in C. `math.sin` and `math.cos` are computed once for equal calls in release builds,
  with the same bits in every mode.
- Calls of C functions with `str` parameters copy each text once; `link` of a library in a usual place no longer runs
  pkg-config, which shortens the start of `fledge run`.
- Many smaller gains in the fast backend, the runtime (strings, sorting, hashing) and the interpreter.
- Arrays of 2 MB and more no longer begin at the same place of a huge page: a loop over several of them was up to four times slower, because their items shared a few places of the cache.
- `encoding.get_le`, `put_le` and the like read and write 2, 4 and 8 bytes in one step; new `encoding.bytes(s)` copies a text into `[u8]`. `json.parse` finds the end of short strings and known keys without looking at each byte.

### Platforms

- Windows x64 with MinGW-w64: runtime, JIT, fast and release builds, the test suite in CI.
- http, websocket, mail and llm on Windows (Winsock 2 and WSAPoll, libcurl and OpenSSL DLLs); `fledge lsp` with
  Windows paths.
- Linux arm64 next to Linux x86-64 and macOS arm64, and Windows arm64. CI runs the whole suite on these and on
  Windows x64, and the Objective-C tests on macOS x86-64.
- Experimental: iOS and Android (`--target`, `fledge spec mobile`), WebAssembly for WASI and the browser
  (`fledge spec wasm`), JavaScript from Fledge and back (`fledge spec interop`).

### Fixes

- A warning anywhere in a program, such as FDG2004 (a change of a value struct that is lost), switched off three
  checks for the whole program: invariants after stores, the parallel code check (FDG0012) and `unchecked`, which
  then stopped on overflow. Warnings no longer change what is checked.
- `fs.remove` of a very deep folder tree could fail when the program ran out of open files; it now keeps at most
  33 folders open, at any depth. `fs.walk` of a tree with paths longer than the system takes is an error instead of a
  list that leaves those files out.
- The package store flushes each folder after a package, a git copy or the lock file is renamed into it, so a crash
  cannot lose the rename.
- Exported structs with mutable fields and nested values now use the natural C alignment. A pair of
  f32 coordinates followed by an int takes 12 bytes. Generated headers check alignment and field offsets.
- Structs and value structs in a map that went through a `mutex`, a channel, `spawn` or a function value were not copied: when the
  thread that made them had ended, the map had garbage.
- A `?` inside a larger expression in a `lock` block returned without unlocking the mutex.
- Release builds call sin and cos by their own names, so results match `fledge run` on macOS.
- `audio.mix` gave different last bits in `run` and `build --release` on ARM64: the C of the standard modules was built
  with fused multiply-add in one and without it in the other. Now `a * b + c` has two roundings everywhere.
- A program now reports a failure writing to standard output, such as a full disk. It exits with 1 if it would have returned 0.
- `audio.write` now reports incomplete WAV files, including errors when closing the file.
- The http server no longer stalls on a large upload after a large answer.
- `http` requests through an `http://` proxy no longer hold the thread of a handler, and `no_proxy` hosts and URLs that
  a proxy variable is not for go straight to their server. Only SOCKS and `https://` proxies still need libcurl.
- An http handler that waits in `http.get`, `http.read`, `mail.send` or `time.sleep` no longer holds its thread: each
  request runs in a coroutine, and one thread has thousands of them open. Handlers stay plain functions.
- A runtime error inside `lock` in an http handler or a job gives the mutex free.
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
  of a handler or timer changes after it was given away. Use a `mutex` or an `atomic`. A module-level `let` that nothing in
  the program changes may be read.
- A value with a `ptr` in it stays on its thread everywhere: parallel code and function values for `spawn`, servers and
  timers refuse it too (FDG0012). One task owns the C object, the others ask it through a channel (`fledge spec c`).
- Data races are compile errors (FDG0011) also when the data has another name: through fields, items, calls, results and
  captured values, in `parallel`, `spawn` of a function value, servers and timers. Some programs without a race are
  refused too; spec/concurrency.md lists them with the way to write them, and the error names it.
- `parallel for e in es { step(e) }` may store new values in the fields of its own item, also of ordinary structs; what
  other items may point to too is not changed in place. A struct that stands twice in `es` stops the loop before it
  starts (FDG1034).
- Empty `parallel for` ranges stay empty even when the bounds are the largest and smallest `long`.
- `vk.reset` keeps one block of memory and clears only the bytes that were used, instead of freeing and clearing 64 KB each time.
- `crypto`, `objc` and `vk.open` synchronize initialization across threads. Concurrent color detection in `terminal`
  keeps the setting chosen by the program.
- An `http.Stream`, a `websocket.Socket` and the file of `log` may be used and closed by several tasks at once.
- One `sqlite.Db` serves all threads: transactions of tasks and handlers never mix, one left open is rolled back, and
  `sqlite.last_id` is that of the task. A `Db` may go through channels and into tasks.
- Arrays over 4 KB and maps that a loop gets from a call, a field, a channel or a `lock` and then grows no longer stop
  the program when a task, a part of parallel code or a request ends. A `return` from such a loop frees what it left.
- A frame loop no longer grows by the items that `g.shots = filter(g.shots, f)` or `g.log = g.log[1..]` leaves out, nor when
  a function with a loop of its own stores a value that is there already (`u.target = t`): `fledge spec memory`.
- A frame loop that stores something the compiler cannot follow still frees what its other statements make, and one that
  stores `c ? Idle : Chase(t, path)` frees its rounds.
- A loop around a `parallel for` that stores texts, arrays or structs into its slots keeps them: a later round could
  overwrite them.
- Function values that call each other through an array, a map or a struct compile again when the program also starts a
  task with a function value, and other data of the same type no longer makes a global `let` unreadable for tasks.
- `main` may wait on a channel for what a `websocket` or `http` handler will send: with `websocket` this was FDG1020
  (deadlock) until somebody connected.
- Threads that end (of each `websocket` connection, of an `http` server that stops, of tasks) give back all their
  memory; a `websocket` server grew by about 17 KB per connection.
- A websocket program no longer ends when the other side closes the connection while it sends. Programs that an `http`
  or `websocket` handler starts with `process` end on Ctrl-C and `kill` again.
- Windows: the same source gives the same `.exe`, without the time of the build.
- json and reflect read enums whose first or every variant holds a value, also recursive ones, inside `T?`, arrays, maps and
  structs; a type whose every value holds another one, without end, is an error that says so. `json.read(Box[int], text)`
  takes an instance of a generic struct, and `fn f() -> Box[int]!` can be written.
- A `match` on an interface value may name every type and have its `_`. Two types of one name from
  several files get the file name in front in the C header of a library (`ma_Vec3`, `mb_Vec3`).
- `json.write`, `json.pretty` and `json.quote` write each byte that is no UTF-8 as `U+FFFD`, so that other programs read the text.
- `reflect.decode` gives an error for values of a type nested deeper than 10000, where the stack overflowed (FDG1009).
- `terminal.strip` takes away titles, links and character sets too. `terminal.key` gives "alt+a" for Alt and a key, which was
  "escape" without the key, knows F1 to F4 of PuTTY and rxvt, and F1 to F5 of the Linux console.
- `fs.rename` of a link onto the file that it leads to is an error; the file was lost.
- `process.set_env` refuses a zero byte, which cut the value off. `image.new` with a size below 0, and `image.get` and
  `image.set` outside the picture, stop with FDG1008. A count such as `{2}` with nothing before it is an error in `regex`.
- `fledge eval` prints texts inside arrays, maps and structs with their escapes.

### Upgrading from 0.5

- `array(2, [0])` now creates two independent rows. Passing an existing row as `array(2, row)` gives
  FDG0032. Use `array(2, copy(row))` for a shallow copy per slot or `map(range(0, 2), i => row)` to
  share it. Calls in the initializer still run once, even for an empty array. See `fledge spec values`.
- A leading `_` no longer makes a name private. Move what must stay private into a folder `internal/`; using it from outside
  is FDG0029 (`fledge spec packages`).
- `random.pcg(seed, stream)`: generators as values, with `draw`, `below`, `weighted`, `sample`, `normal` and others
  (`fledge spec random`). Their numbers never change. The functions without a generator give the same as before.
- `random.f64` gives other values for the same seed: it takes the xoshiro256+ output that the generator's authors advise
  for doubles. `random.int`, `bits`, `pick` and `shuffle` give the same as before. The sequence of a seed may change in
  any release, so store the values, not the seed, where they must stay.
- `float` used to be 64-bit: run `fledge fix --migrate-float FILE` (it rewrites `float` to `f64`), except in shader
  and vector code that should be f32.
- `{` and `}` in plain strings are now literal: drop doubled braces; use `$"..."` where you interpolate.
- `fledge fmt` indents with tabs; run it once over your files.
- The error of a `csv.Reader` is a function; `fledge fix FILE` rewrites it. Its text now starts with `csv: `.
- Packages: a git package whose fledge.toml has dependencies of an index needs `[registry]` with `index = "..."`, and
  `fledge publish` works only in a git repository.

  | Before | Now |
  |---|---|
  | `if r.err!="" { print(r.err) }` | `if csv.err(r)!="" { print(csv.err(r)) }` |

## Earlier versions

- 0.5: 32-bit `int` with overflow checks, `long`, `u64`, `i128`, `u128`, small storage types; regions instead of a
  collector; programs of several files; macOS arm64.
- 0.4: enums with values and `match`.
- 0.3: inline functions, `filter`, `map`, `sum`, `count`; compound bit assignment.
- 0.2: maps, sorting, constants, characters, loops over arrays, string functions.
- 0.1: the compiler (Cranelift and C backends), the language reference, tests and benchmarks.
