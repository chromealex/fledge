# Fledge 1.0 — Revision 2 roadmap

Approved 18 December 2026. Companion: [release criteria](RELEASE-1.0.md). All 24 stages are in scope; P0/P1 denotes sequencing priority, not permission to omit P1. Existing requirements remain binding. Branch names below are existing assignments from HANDOFF.md or explicitly proposed names, not claims that new branches exist.

## 01. Merge batch 3 (P0)

- [ ] Acceptance: Integrate existing branches; full suite green on exact head.
- Workstream: `merge-batch3`
- State, 19 Dec: open. Done: every branch and rev2 are in main (0ace8ef5); the whole suite passed on this Mac on 3590bfbd (91 shell tests; 16 parts skipped, each named); Linux x64 and Linux arm64 are green on c6d64403 (run 50497222649). In the same run macOS arm64 failed in tests/hot.sh and package_security.sh, Windows x64 in net.sh and bench.sh. Repairs of hot.sh and net.sh are in main, not yet seen in CI; the one of bench.sh is on claude/readme-charts. Missing: package_security.sh, and a green run for both.

## 02. JIT crash fixes (P0)

- [x] Acceptance: Resolve parallel recursion SIGILL; retain regression tests.
- Workstream: `hardening`
- State, 19 Dec: done. tests/stack.sh (endless recursion in `parallel` is FDG1009, up to 12 times in a row, also in the JIT and with a sanitizer), tests/net/check.py (handlers of servers); on this Mac on 3590bfbd, on Linux x64 and arm64 in run 50497222649.

## 03. Differential fuzzing (P0)

- [ ] Acceptance: 24h clean campaign; four execution modes agree; HTTP/WebSocket fuzz; C UB checks.
- Workstream: `hardening`
- State, 19 Dec: open. Done: a test for each finding (experiments/hardening/README.md, rows 1 to 25; rows 23 to 25 are about to land); tests/fuzz.sh fuzzes http and websocket for 10 s. Missing: the final campaign on the frozen commit (tools/difffuzz/final.py, 24 hours on 14 cores, with UBSan), and the 4 hours of http and websocket fuzzing that ACCEPTANCE.json asks for.

## 04. Memory safety (P0)

- [ ] Acceptance: Sanitizers where supported; lifetime, FFI, closure and long-running leak tests.
- Workstream: `memory-footprint`
- State, 19 Dec: open. Done: tests/memory.sh with ASan, tests/ok/replaced.fdg, keep_lent.fdg and task_ends.fdg, tests/objc.sh, embed.sh and export.sh. Missing: the fuzz campaign on the repaired memory code; one ASan message in a larger objc test that is not explained; nested loops, and loops that free what calls stored; the run of hours of the leak test (tests/leak/leak.py), which must find no growth in any of its four programs. Known growth of release builds in runs of 1.6 minutes, and the steps of the memory work it waits for: server 2.2 KB a round (step 1, planned for 21 Dec); game.fdg 2 MB a level (1 and 3, 24 Dec); endless.fdg, one level that never ends, 3.2 KB a frame (1, 1b, 3 and 4, 26 Dec; an object stored out of an event has no solution yet); tasks.fdg 23 KB a round (freeing of channels, tasks, mutexes and atomics, 22 Dec). A program leaves this list when leak.py finds no growth in it; leak.py itself makes no exception for them.

## 05. Concurrency safety (P0)

**Task cancellation moved to 1.1 (the owner, 19 Dec).**

- [ ] Acceptance: Document memory model; atomics, races, nested parallel, cancellation, errors; 1–128 threads.
- Workstream: `ecs-concurrency`
- State, 19 Dec: open. Done: tests/threads.sh with 1, 2, 8 and 128 threads in `fledge test` and the interpreter, the order between threads in spec/concurrency.md (tests/ok/memory_model.fdg), the CI job `thread sanitizer` (green in run 50497222649). Missing: the check of data shared under a second name; one SQLite database for many threads, and the same rule for Postgres; the rule for C pointers; tasks, channels, mutexes and atomics are never freed; release builds at those thread counts. Cancellation: moved to 1.1 by the owner.

## 06. Language semantics freeze (P0)

- [ ] Acceptance: Stable/experimental classification; numeric edge cases, SIMD, aliasing and deterministic compilation.
- Workstream: `spec-freeze`
- State, 19 Dec: open. Done: tests/semantics.sh, tests/determinism.sh, the tables of spec/stability.md, contracts (tests/contracts.sh, tests/static_contracts.sh). Missing: the owner's decision on the status of each feature; value and reference semantics with aliasing in spec/values.md; tests for shared value structs and the sign of zero; the line of vector integer overflow; a list of the vector operations that are compared; invariants of structs from other files; semantics.sh twice more on Windows.

## 07. Native ABI (P0)

**Experimental in 1.0, stable in 1.1 (the owner, 19 Dec).**

- [ ] Acceptance: ARM64/x64 calling conventions, layout, callbacks, ownership, versioning and C++/Rust/Swift/C#.
- Workstream: `c-export`
- State, 19 Dec: open. Done: layout, callbacks and ownership (tests/export.sh; on Linux x64 and arm64 in run 50497222649), hosts in C++, Rust, Swift and C# (tests/export_langs.sh). Missing: a green CI run with export_langs.sh. A stable interface: moved to 1.1 by the owner.

## 08. Embedding and sandbox (P0)

- [x] Acceptance: Permissions, FFI bypass, VM isolation, host termination, hot reload; no mandatory caps/watchdogs.
- Workstream: `script-embedding / embed-limits`
- State, 19 Dec: done. tests/embed.sh, embed_limits.sh (permissions, C code refused, separate programs, stopping from the host), embed_script.sh, hot.sh; spec/embedding.md says that no limit is set by default; on this Mac on 3590bfbd, on Linux x64 and arm64 in run 50497222649. On Windows only embed.sh runs. The profiler belongs to stage 21.

## 09. Package security (P0)

- [ ] Acceptance: Lockfiles, offline, transitive conflicts, monorepo, integrity, path traversal and dependency confusion.
- Workstream: `proposed: package-security`
- State, 19 Dec: open. Done: tests/package_security.sh, packages.sh, registry.sh, index_repo.sh, fs_links.sh and package_capabilities.sh; on Linux in run 50497222649. Missing: a green Windows run of them; letter case and Unicode in names; flushing and locks of the package store; a threat model judged by someone other than its author.

## 10. Platform acceptance (P0)

- [ ] Acceptance: Clean install and runtime on macOS/Linux arm64/x64, Windows x64; iOS/Android/Web cross-build and runtime.
- Workstream: `mobile-web / ci-main`
- State, 19 Dec: open. Done: the installer, then run, test and a release build on clean runners of Linux x64, Linux arm64, macOS arm64 and Windows x64; the jobs for the Android emulator, the iOS simulator and WebAssembly (all in run 50492599130 of main). Missing: the clean install on Intel Macs, which only release.yml has; a green Windows job of the whole suite.

## 11. Full Metal (P0)

- [ ] Acceptance: Intel and ARM, ownership and selector performance; real scene.
- Workstream: `metal-full / objc-interop`
- State, 19 Dec: open. Done: tests/objc.sh on arm64 and, on this Mac, on x86-64 under Rosetta (8ad18a55). Missing: proof on a real Intel Mac with a GPU of its own (Intel or AMD): CI's Intel Macs have only a virtual GPU (Apple Paravirtual device); a leak when a callback grows an array or map of its surroundings; selector calls measured against Objective-C; the real scene (tests/scene.sh) in main.

## 12. Graphics acceptance (P0)

- [ ] Acceptance: Vulkan, D3D12, WebGPU, WebGL2 and GLES applicable targets; real scenes.
- Workstream: `vk-window / com-interop / js-interop / shaders-gles`
- State, 19 Dec: open. tests/scene.sh draws one real scene on every target and compares it with a reference; it is on claude/real-scene and waits to land. Passed there: Vulkan, D3D12 and WebGPU in run 50493364716; GLES in run 50496725958; the last version for WebGL2 only on this Mac. Missing: the landing and a green run of main. All but Metal ran on software renderers.

## 13. AIVERSE shaders (P0)

- [ ] Acceptance: 1040/1040 blocks; f16, ray query and mesh.
- Workstream: `shaders-aiverse`
- State, 19 Dec: open. Done: f16, ray queries, mesh shaders, arrays in structs, mip levels, gradients, depth output, the proof script, texture tables (EXPERIMENTAL, not run on D3D12). 1,034 of 1,039 blocks use only features that exist (text search); 64 ported, 64 valid, 25 compared with the original on Metal (62 drawn at random, 2 chosen for texture tables; HLSL with glslang only, one not at all). Missing: the proof on the release commit. The criterion is now the one in RELEASE-1.0.md: all needed features but five places, proof by a random sample.

## 14. Runtime performance (P1)

- [ ] Acceptance: All speed tables, cold start, p99, allocator, scaling, energy and shader compile; honest exceptions.
- Workstream: `final-tuning / win-*`
- State, 19 Dec: open. Done as measurements: threads (bench/parallel, bench/threads), shader compile time (bench/shaders), latency of http (bench/modules), CPU energy of every program on macOS (bench/run.py, bench/REPRODUCE.md). Missing: all tables on the release commit; tables for cold start and the allocator; a reason for each lost row of bench/LOSSES.md (four have one).

## 15. Memory footprint (P1)

- [ ] Acceptance: Peak memory tables, streaming, zero-copy, RSS floor; no weaker checks.
- Workstream: `memory-footprint / win-*`
- State, 19 Dec: open. Missing: the tables of peak memory on the release commit; the RSS floor; tests/stream.sh and the documentation of streaming; zero-copy is only a proposal.

## 16. Binary size (P1)

- [ ] Acceptance: Program/source size tables and runtime trimming; reproducible measurements.
- Workstream: `win-core / win-*`
- State, 19 Dec: open. Missing: the trimmed runtime (claude/win-core-trial, waits to land: hello 54,216 to 34,088 bytes), the size tables after it, measured on the release commit. bench/reproduce.sh has every group of benchmarks.

## 17. Compiler scalability (P1)

- [ ] Acceptance: 100k/1M lines, incremental/parallel builds, cache invalidation, import graphs, generics and LSP latency.
- Workstream: `compiler-scale`
- State, 19 Dec: open. Done: tests/scale.sh, tests/build_cache.sh; chains of thousands of `+` or `else if` work and deeper code is an error (tests/deep.sh); preliminary numbers in bench/scale (1M lines: check 1.7 s, build after one change 5.5 s, hover 1.9 s). Missing: the run on the release commit, the comparison with C, Rust and Go, a test of unusual import graphs.

## 18. AI-native tooling (P1)

- [x] Acceptance: context, query, api, impact, verify, fix preview, spec JSON, explain, MCP, AGENTS.md; inventory first.
- Workstream: `proposed: ai-tooling`
- State, 19 Dec: done. Done: context, query, api, impact, verify, fix --preview, spec --json, explain, MCP, AGENTS.md (tests/agents.sh, explain.sh, spec.sh, devtools.sh; on Linux in run 50497222649). The inventory is release-1.0-rev2/INVENTORY.md.

## 19. AI benchmark (P1)

**Moved to 1.x (the owner, 19 Dec). Does not block 1.0.**

- [ ] Acceptance: Matched tasks/model/budget across Fledge, Rust, Go, Python, TS, C++, Zig; tokens, first-pass, repairs, time, hallucinations, cost, regressions.
- Workstream: `proposed: ai-benchmark`
- State, 19 Dec: moved to 1.x by the owner (19 Dec).

## 20. AIVERSE demo (P1)

**Moved to 1.x (the owner, 19 Dec). Does not block 1.0.**

- [ ] Acceptance: 1M entities, 10k scripts, jobs, SIMD, stable RSS, hot reload, C++, networking, serialization, graphics and debugger; no full port.
- Workstream: `proposed: aiverse-acceptance`
- State, 19 Dec: moved to 1.x by the owner (19 Dec).

## 21. Developer tools (P1)

- [ ] Acceptance: LSP/DAP, init, doctor, fmt check, lint, test filter, coverage, profiling, JSON reports and completion; inventory first.
- Workstream: `editor / debugger; proposed: devtools`
- State, 19 Dec: open. Done: init, doctor, lint, fmt --check, test filter, coverage, completion, LSP and DAP (tests/devtools.sh, lsp.sh, debug.sh, fmt.sh; on Linux in run 50497222649). The inventory is release-1.0-rev2/INVENTORY.md. Missing: the profiler (claude/dev-tools-profiler).

## 22. Documentation and site (P1)

- [ ] Acceptance: Searchable docs, playground, migration guides, FDG coverage, compatibility and changelog.
- Workstream: `site / docs-from`
- State, 19 Dec: open. Done: 11 migration guides (tests/fix_from.sh), an entry for every code (tests/explain.sh), COMPATIBILITY.md (tests/spec.sh). Missing: the site with search and playground (claude/site-bench, waits to land) and a check of the published pages; the last reading of CHANGELOG.md.

## 23. Release engineering (P0)

- [ ] Acceptance: Clean runner install, five desktop archives, SHA256, macOS signing/notarization, reproduce.sh.
- Workstream: `release-extras / release-eng`
- State, 19 Dec: open. Done: release.yml builds five archives with SHA-256 and installs each on a clean runner. Missing: a green rehearsal on main (its four runs were on a branch, none green); signing and notarizing the macOS programs, which happens on the owner's Mac on release day and waits for the notarytool profile (only macOS programs are signed); bench/reproduce.sh run whole.

## 24. Final acceptance (P0)

- [ ] Acceptance: All criteria evidenced on exact release SHA; full tests, clean benchmarks, readiness report, explicit owner approval before tag/publish.
- Workstream: `proposed: release-acceptance`
- State, 19 Dec: open. Closes last, on the release commit: the suite on every platform, the benchmarks on a quiet Mac, the readiness report, the owner's yes. tools/release_evidence.py and ACCEPTANCE.json are in main.

## Execution and dependencies

Run 01–05 immediately; freeze semantics and ABI (06–08) before final compatibility acceptance. Run 09–22 concurrently where independent, integrating against current main. Stage 23 can prepare artifacts early; stage 24 follows all other stages. Each stage records architecture/API, changed files, tests, limitations and next steps. Use claude/* branches, no force push, full green suite before merge. No tag or publication without owner approval.

## Release boundaries

1.1: plugins/vtables, public registry, expanded AI API, Windows ARM64. 1.2: additional platforms (including proposed RISC-V), distributed compilation. 1.3: GPU compute. 1.4: whole-program optimization/PGO. 2.0: breaking semantics only if needed. Full AIVERSE port follows 1.0.

## Schedule

Original target: 22 December ±1 day, subject to acceptance. Expanded scope planning estimate: RC 3–5 days, stable public release 10–20 days, production-ready AIVERSE integration 20–40 days; not commitments. Re-estimate after inventory and CI. No fabricated benchmark wins or reduced safety checks.
