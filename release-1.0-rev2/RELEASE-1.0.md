# Fledge 1.0: release criteria

1.0 ships when every box below is checked. A benchmark loss, an equal result or a regression blocks 1.0.
The release is a git tag only (the owner, 21 Dec): nothing is signed, notarized or published.
Repeat the comparisons on a quiet machine on the exact release commit.

## Must have

- [ ] **CI green** on Linux, macOS and Windows (x64 and arm64) on the release commit,
      including the net, data, llm, threads and memory suites.
- [x] **Windows networking**: http, websocket, mail (and so llm) work on Windows and run in CI (branch
      claude/windows-net).
- [ ] **No known miscompiles**: the differential fuzzer (JIT, release C build, bytecode VM, closure interpreter
      give the same output) runs at least 24 hours in total over all modules with nothing new; every finding is
      fixed and kept as a test (claude/hardening). The http and websocket fuzzers run clean too.
- [ ] **Spec frozen**: SPEC.md and spec/*.md match the implementation; every feature is marked stable or
      experimental; stable features don't change without a 2.0 (claude/spec-freeze).
- [ ] **Docs complete**: spec pages, module pages, migration pages for agents (`fledge spec from-<lang>`,
      claude/docs-from), error code list (every FDG code has a page), README install section.
- [ ] **Release builds**: `fledge --version` prints 1.0.0; a release workflow builds macOS arm64 and x64,
      Linux x64 and arm64, Windows x64 and arm64 archives with SHA-256 checksums (claude/release-eng).
- [ ] **Install works from scratch** on each platform: `curl | sh` installer, PowerShell installer, Homebrew
      formula draft; checked on clean CI runners, then `fledge run`, `fledge test` and `fledge build --release` on a
      hello-world project.
- [ ] **Editor support**: VS Code extension with highlighting and `fledge lsp` (diagnostics, go to definition,
      hover with types, fixes as code actions, format on save); TextMate grammar for other editors
      (claude/editor).
- [ ] **CHANGELOG** for 1.0.
- [ ] **No benchmark regressions** against the clean full run (claude/bench-full).

## Also in 1.0 (owner, 18 Dec)

- [ ] **Value structs** (`value struct`, copy on assignment, flat fields; claude/mutable-value-structs).
- [ ] **Interfaces and operators** (`interface`/`impl`, dispatch for known types and plugins, operator functions, bounds; claude/interfaces).
- [ ] **C API** `@export` + `--lib`, with debug checks for stale results, `--prefix`, `@c` (claude/c-export).
- [ ] **Debugger**: `build -g`, `--trace`, `fledge dap`, lldb formatters (claude/debugger).
- [ ] **Script embedding** replacing Lua, with limits and hot reload (claude/script-embedding, claude/embed-limits).
- [ ] **ECS concurrency**: freeze, atomics, ring, job graph (claude/ecs-concurrency).
- [ ] **Targets**: iOS, Android, Web (claude/mobile-web, claude/wasm, claude/js-interop).
- [ ] **Graphics**: Vulkan in a window, Metal via objc, D3D12 via COM, WebGL2/WebGPU, GLES shaders
      (claude/vk-window, claude/objc-interop, claude/com-interop, claude/js-interop, claude/shaders-gles).
- [ ] **Scale**: 100k and 1M-line projects (claude/compiler-scale).
- [ ] **Memory**: the memory-footprint work that is measured and passing tonight (claude/memory-footprint).
- [ ] **Benchmarks**: multithreaded tables for all languages, C#/Java/Kotlin/Go/Swift/Zig columns, Slang and
      rust-gpu in the shader tables (claude/bench-parallel, claude/bench-langs, claude/shaders-slang).
- [ ] **Final tuning** that is measured and passing tonight (claude/final-tuning).

- [ ] **Website on GitHub Pages**: std docs with search, generated from the code (/docs), and a playground that runs
      Fledge in the browser with no server (/play) (claude/site).
- [ ] **COMPATIBILITY.md**: what 1.0 promises not to break (language, std, CLI, FDG codes), what is experimental,
      editions, deprecation (claude/release-extras).
- [ ] **Reproducible benchmarks**: `bench/reproduce.sh` regenerates the tables and charts on any machine (claude/release-extras).
- Moved to 1.x (the owner, 21 Dec: the release is a git tag only): **Signed and notarized macOS binaries** (Developer ID,
  hardened runtime). Windows stays unsigned (the owner, 18 Dec).

## Also in 1.0 (owner, 18 Dec, 13:43 UTC): tag waits for these

- [ ] **Beat or tie the best rival in every benchmark**: a goal, no longer a condition of the tag (the owner, 22 Dec: rows
      still lost go to 1.1 and are reported with a reason). `python3 bench/losses.py --require-first --allow-ties` checks it.
      Check each table's main result, each chart's baseline and both Fledge builds for channels.
      A difference up to 3% of the larger magnitude counts as a tie. Report every gap in bench/LOSSES.md.
      No benchmark-specific shortcuts or weaker checks. Keep workloads and result validation equivalent.
- [ ] **Match or beat C and Rust on memory everywhere** (bench/LOSSES.md): streaming APIs for csv, sqlite
      and regex (row and match iterators), zero-copy strings, smaller runtime.
- [ ] **Program and source size** (bench/LOSSES.md), with the same rules.
- [ ] **Full Metal**: Objective-C interop on x86-64 macOS too, automatic ownership (no manual retain/release),
      selector calls as fast as Objective-C.
- [ ] **All AIVERSE shaders**: every feature that their 1,039 blocks need (f16, ray queries, mesh shaders, automatic mip
      level, arrays in structs, depth output), except the five blocks that pass addresses in buffers or encode draws.
      1,034 of 1,039 blocks use only features that exist (text search); 64 ported, 64 valid, 25 compared with the original
      (62 drawn at random, 2 chosen for texture tables; HLSL with glslang only, one not at all: experiments/aiverse/README.md).
      Texture tables are EXPERIMENTAL; on D3D12 they run on WARP in CI since 24 Dec. The rest is ported when AIVERSE moves, after 1.0.

## Added on 20 December

The owner moved the 1.1 work into 1.0 except the compiler written in Fledge.
Each item below blocks the tag. The stage numbers refer to [the roadmap](ROADMAP-1.0.md).

- [ ] 04, 11: reclaim memory in system callbacks and long-running loops, including growing text in fields.
- [ ] 05: cancel running tasks, enforce sharing rules for row fills and let a C library declare thread safety.
- [ ] 06: deterministic Q16.16 and Q32.32 arithmetic and invariant checks on every change of a struct.
- [x] 07: stable exported C ABI and plugin implementations of interfaces loaded at run time through vtables.
- [ ] 09: a working public package index with search, installation and validation. Get approval for live changes.
- [ ] 10, 23: native Windows ARM64 builds, tests, archive, checksum and installation on a clean runner.
- [ ] 13: shader helper functions taking buffers.
- [ ] 14, 15: prove safe JIT index arithmetic with a dedicated fuzzer. Measure interning separately for
      compiler identifiers, equal literals, JSON keys and CSV headers. Keep it where the measurements justify it.
- [ ] 18: expand the agent API, document its JSON and test it through the CLI and MCP.

## Explicitly after 1.0

- **1.1: compiler written in Fledge.** The Rust compiler ships in 1.0.
- **After 1.0: porting AIVERSE** to Fledge (the owner, 18 Dec). Estimates are in experiments/aiverse/README.md.
- Token-saving syntax proposals (claude/tokens): each needs the owner's decision; additive ones can land in 1.x,
  anything breaking waits for 2.0.
- Official submissions to public benchmarks (TechEmpower, Benchmarks Game).
- Editors other than VS Code (beyond the TextMate grammar).
- Windows code signing (no certificate).

## Release itself

Tagging v1.0.0 needs the owner's approval. The release is the tag (the owner, 21 Dec): no GitHub release, no signed
or notarized binaries and no change to the live fledge-index are published with it.


## Revision 2 — approved 18 December 2026

All original requirements remain in force. The 24-stage roadmap in this directory adds acceptance gates; no original feature is removed. Resolve contradictions in the original checklist against the owner's latest decisions in HANDOFF.md. No tag or publication without explicit owner approval.

- [ ] Compiler semantic parity across JIT, C/AOT, bytecode and interpreter; no known miscompiles or unexplained crashes; regression corpus and deterministic builds.
- [ ] Memory safety audit: ASan/UBSan/TSan/LSan where supported, lifetime/FFI tests, long-running leak tests.
- [ ] Concurrency model documented; atomics, races, nested parallelism and error propagation tested on 1–128 threads where hardware permits.
- [x] Stable C ABI for `@export` libraries: calling conventions, layout, callbacks, ownership, versioning and C++/Rust/Swift/C# interoperability.
- [ ] Embedding permissions, FFI bypass tests, VM isolation, host-requested termination and hot reload. No mandatory global memory caps or watchdogs.
- [ ] Package integrity, lockfiles, offline builds, transitive resolution and malicious archive/path tests. Check the public package index end to end.
- [ ] Compiler scale: 100k/1M lines, incremental rebuild, cache invalidation, import graphs, generics and LSP latency.
- [ ] Developer tools: init, doctor, fmt --check, lint, test filtering, coverage, profiling, machine-readable reports and completion; inventory existing implementations first.
- [ ] AI-native tooling: context, query, api, impact, verify, fix preview, spec JSON, explain, MCP and AGENTS.md.
- Moved to 1.x (the owner, 19 Dec): AI benchmark: tokens, first-pass success, repair iterations, elapsed time, API hallucinations, cost and regressions versus Rust, Go, Python, TypeScript, C++ and Zig.
- Moved to 1.x (the owner, 19 Dec): AIVERSE integration demo (not full port): 1M ECS entities, 10k scripts, jobs, SIMD, networking, serialization, hot reload, native callbacks, debugger, 3D scenes on Metal/Vulkan/D3D12 and 1040 shader blocks.
- [ ] Platform acceptance: macOS arm64/x64, Linux arm64/x64, Windows arm64/x64; iOS/Android arm64 and WebAssembly cross-build and runtime; graphics where applicable.
- [ ] Performance: cold start, p99 latency, allocator, scaling, energy where measurable, shader compilation, incremental build; equivalent semantics and reproducible measurements.
- [ ] Release artifacts verified on clean machines (signing moved to 1.x on 21 Dec), checksums, docs, compatibility policy, final readiness report and owner approval.

Every stage requires implementation, tests, commit and handoff documenting architecture/API, changed files, results, limitations and next steps. Independent stages may run concurrently. Merge only after green full tests; never force-push main. Experimental features must be explicitly marked. No benchmark-specific shortcuts or weakened checks.

## Added on 19 December (the owner's decisions)

- [ ] Loop regrouping: a general release pass with exact rounding, bit-identical results, checked by differential fuzzing (claude/loop-blocking).
- [ ] Every hand-written asm function has a plain reference version, and tests compare their results (claude/asm-reference).
- [ ] Compression and image benchmarks also on files that nobody tuned for, with small inputs and fresh processes (claude/asm-reference).
- [ ] Compile-time contract checks for simple cases: a certain violation is a compile error, a proven check is removed, everything else stays checked at run time (claude/static-contracts).
- [ ] Own gzip/deflate decompressor: fuzzed against zlib, measured on ARM (claude/inflate).
- [ ] Privacy through `internal/` folders; a leading `_` has no meaning (claude/merge-rev2).
- [ ] A package that uses a capability it does not declare is a compile error (claude/package-security).
- [ ] Every execution mode gives the same floating-point bits, the C runtime included (claude/asm-reference, claude/semantics).
- [ ] No data races through function values: a function that changes captured data or globals cannot go to another thread, an HTTP handler or a job; compile error (claude/semantics).
- [ ] An index that is provably always out of range is a compile error; possible ones stay run-time checks (claude/static-contracts).
- [ ] PNG writing picks stronger compression for patterned images, if it costs little time (claude/win-media).
- [ ] Cancel running tasks in threads and release their resources (restored on 20 Dec).
