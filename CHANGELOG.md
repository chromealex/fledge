# Changelog

Fledge follows semantic versioning from 1.0 on: features marked stable in SPEC.md and spec/*.md do not change
before 2.0. Features marked experimental may still change in 1.x.

## [1.0.0] - unreleased

The first stable release. Everything below is new since 0.5; earlier versions are summarised at the end.

### Install

- Prebuilt archives for macOS (arm64, x64), Linux (x64, arm64; glibc 2.34 or newer) and Windows x64 (10 or newer), each with a
  SHA-256 checksum. `fledge` is one file: the runtime, the standard modules and the spec pages are inside it.
- `install.sh` (`curl -fsSL .../install.sh | sh`) and `install.ps1` (`irm .../install.ps1 | iex`) download a release,
  check its checksum and install to `~/.fledge/bin`; `--prefix` and `--version` choose another folder or release.
- A Homebrew formula (packaging/homebrew/fledge.rb).
- `fledge --version` (`-V`) prints the version and the commit it was built from.

### Language

- Optional values `T?` and results `T!` / `T!E`: `none`, `if let`, `??`, `?`, `fail`; an unhandled error is FDG1018.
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

### Standard modules

`use NAME` loads a module built into the compiler; `fledge spec NAME` prints its page.

- Core: math, random, time, encoding, unicode, collections (Set, Deque, Heap, SortedMap, Counter, LRU), vector.
- Text and data: json (read into and write any struct), csv (files of any size), regex (linear time), url, html,
  config (TOML and .env), log, cli (options and generated `--help`).
- System: fs, process, terminal, c (call C libraries with `extern fn` and `link`).
- Data stores and archives: sqlite, postgres, zip, crypto.
- Network: http client and server (strict parser, timeouts, TLS), websocket, mail, jobs.
- llm: Anthropic Messages API and OpenAI-compatible chat, with tools, streaming and JSON output.
- Media: image (PNG and more, resize, crop), audio, window (offscreen and SDL2).

### Tools

- Editor support: `fledge lsp`, a language server (diagnostics, go to definition, hover with types, fixes as code
  actions, format on save), a VS Code extension (editors/vscode) and a TextMate grammar for other editors
  (editors/textmate); see spec/editors.md.
- Shorter output for agents: `fledge test` lists only failing tests (`--all` lists every one), errors name their
  file only when it is not the main file, repeated errors are folded.
- `fledge run --interpret` and `test --interpret`: a bytecode interpreter that makes no machine code; also for
  `eval`, `repl` and `watch`.
- `fledge eval`, `fledge repl` and `fledge watch`.
- `fledge fmt`: one tab per block level; `--check` lists unformatted files.
- `fledge fix --migrate-float` rewrites code written for the old 64-bit `float`.
- `fledge shader`: GPU code (MSL, WGSL, SPIR-V, HLSL) from `@vertex`, `@fragment` and `@compute` functions.
- `fledge build --release --emit-c FILE` keeps the generated C; `--native` targets this processor only.
- libfledge: embed the compiler in a C program (include/fledge.h, spec/embedding.md).
- `fledge FILE` runs a file, so `#!/usr/bin/env fledge` scripts work.

### Speed and memory

- Release builds compile their C in parallel units and cache object files; rebuilding after a small change is quick.
- Small functions of standard modules are inlined in all backends.
- Loops that store into older data free what they do not keep, in both backends; long texts and file buffers are
  freed with their region (spec/memory.md).
- Vector code (NEON, SSE2, AVX2) for text search, base64, hex and regex prefilters; `FLEDGE_NO_ASM=1` turns it off.
- Many smaller gains in the fast backend, the runtime (strings, sorting, hashing) and the interpreter.

### Platforms

- Windows x64 with MinGW-w64: runtime, JIT, fast and release builds, the test suite in CI.
- Linux arm64 and macOS arm64 next to Linux x86-64; CI runs the whole suite on all four on every push.

### Fixes

- Release builds call sin and cos by their own names, so results match `fledge run` on macOS.
- The http server no longer stalls on a large upload after a large answer.
- Image decoding on Linux x86-64 read the size too early.
- Many fixes found by the differential fuzzer (JIT, release C, bytecode interpreter must agree) and by the http and
  websocket fuzzers under ASan and UBSan.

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
