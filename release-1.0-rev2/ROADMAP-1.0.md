# Fledge 1.0 — Revision 2 roadmap

Approved 18 December 2026. Companion: [release criteria](RELEASE-1.0.md). All 24 stages are in scope; P0/P1 denotes sequencing priority, not permission to omit P1. Existing requirements remain binding. Branch names below are existing assignments from HANDOFF.md or explicitly proposed names, not claims that new branches exist.

## 01. Merge batch 3 (P0)

- [ ] Acceptance: Integrate existing branches; full suite green on exact head.
- Workstream: `merge-batch3`
- State, 19 Dec: open. Done: every branch and rev2 are in main (0ace8ef5); the whole suite passed on this Mac on 3590bfbd (91 shell tests; 16 parts skipped, each named); Linux x64 and Linux arm64 are green on c6d64403 (run 50497222649). Missing: one finished green run for macOS arm64 and Windows x64.

## 02. JIT crash fixes (P0)

- [x] Acceptance: Resolve parallel recursion SIGILL; retain regression tests.
- Workstream: `hardening`
- State, 19 Dec: done. tests/stack.sh (endless recursion in `parallel` is FDG1009, up to 12 times in a row, also in the JIT and with a sanitizer), tests/net/check.py (handlers of servers); on this Mac on 3590bfbd, on Linux x64 and arm64 in run 50497222649.

## 03. Differential fuzzing (P0)

- [ ] Acceptance: 24h clean campaign; four execution modes agree; HTTP/WebSocket fuzz; C UB checks.
- Workstream: `hardening`
- State, 19 Dec: open. Done: a test for each finding (experiments/hardening/README.md, rows 1 to 25; rows 23 to 25 are about to land); tests/fuzz.sh fuzzes http and websocket for 10 s. Missing: the final campaign on the frozen commit (tools/difffuzz/final.py, 24 hours on 14 cores, with UBSan), and the 4 hours of http and websocket fuzzing that ACCEPTANCE.json asks for.

## 04. Memory safety (P0)

- [ ] Acceptance: Sanitizers, FFI, closures, long-running loops, field updates and system callback lifetimes.
- Added 20 Dec: Repeat iOS and MTKView callbacks. Replace lists, maps and text. Check retained values after return, nested loops, writes through arguments and text growth in fields.
- Workstream: `memory-footprint`
- 22 Dec: the objc ASan runs (basic, own, keep, grow, held) are clean. The one use of a freed object left, an argument whose owner lets it go inside a callback, crashed main before 1657dd6d (tests/objc/held.fdg, FDG1033) and is fixed there.
- State, 19 Dec: open. Done: tests/memory.sh with ASan, tests/ok/replaced.fdg, keep_lent.fdg and task_ends.fdg, tests/objc.sh, embed.sh and export.sh. Missing: the fuzz campaign on the repaired memory code; nested loops, and loops that free what calls stored; a leak test that runs for hours.

## 05. Concurrency safety (P0)

- [ ] Acceptance: Memory model, races, nested parallelism, task cancellation, parallel row fills, C thread safety and errors on 1–128 threads.
- Added 20 Dec: Exercise cancellation before and during work and its race with completion. Keep unmarked C handles confined. Check disjoint rows and reject shared mutable rows.
- Workstream: `ecs-concurrency`
- State, 19 Dec: open. Done: tests/threads.sh with several thread counts, the CI job `thread sanitizer` (green in run 50497222649). Missing: the memory model in spec/concurrency.md; the check of data shared under a second name; one SQLite database for many threads, and the same rule for Postgres; the rule for C pointers; tasks, channels, mutexes and atomics are never freed; a run with 128 threads.

## 06. Language semantics freeze (P0)

- [ ] Acceptance: Stability, numeric edge cases, fixed-point numbers, SIMD, invariants, aliasing and deterministic compilation.
- Added 20 Dec: Compare fixed-point results across platforms and modes. Check each mutation of a structure after type checking, including writes through another name. Evaluate the target once.
- Workstream: `spec-freeze`
- State, 19 Dec: open. Done: tests/semantics.sh, tests/determinism.sh, the tables of spec/stability.md, contracts (tests/contracts.sh, tests/static_contracts.sh). 22 Dec: the owner decided the statuses, only the core of the language is stable in 1.x; the standard modules, the command line, the C ABI and the rest are experimental (spec/stability.md). Missing: value and reference semantics with aliasing in spec/values.md; tests for shared value structs and the sign of zero; the line of vector integer overflow; a list of the vector operations that are compared; invariants of structs from other files; semantics.sh twice more on Windows.
- 23 Dec: written as every mode does it today, with no new promises (the coordinator, 22 Dec, after the check of all
  modes): aliasing in spec/values.md (tests/semantics/aliasing.fdg); int lanes of vectors stop on overflow, long, u64
  and uvec lanes wrap, the sign of zero as IEEE (spec/modules/simd.md, tests/semantics/simd_lanes.fdg and cases 30
  and 31 of errors.cases); the list of the vector operations that are compared is in spec/modules/simd.md. Shared
  value structs and the sign of zero already had tests (value_shared.fdg, zero_sign.fdg). Left: invariants of structs
  from other files; the runs of semantics.sh on Windows come from the CI runs, the manual one is on 29 Dec.
- 23 Dec, evening: invariants of structs from other files checked in 30 cases (`use x as y`, folders, a third file that
  changes the struct, nested structs of three files, helpers and constants in the clause, two structs of one name,
  globals, impl, value and generic structs) in run, interpret, tree and release; tests/contracts.sh keeps 12 of them.
  The one gap was not about files: any warning in the program left out the checks after stores, FDG0012 and
  `unchecked` (fixed in src/check.rs; tests in contracts.sh, globals.sh, modes.sh). Left: the Windows runs of semantics.sh.

## 07. Native ABI (P0)

- [x] Acceptance: Stable exported C ABI on ARM64/x64, ownership, callbacks, versioning, C++/Rust/Swift/C# and plugins with vtables.
- Added 20 Dec: Freeze the generated C ABI after checking an independently built client. A plugin adds a type unknown at host build time. Test dispatch, version mismatch and lifetime.
- Workstream: `c-export`
- State, 21 Dec: done. The owner approved the freeze (21 Dec): C ABI 1 and plugin provider ABI 1 stay the same in 1.x;
  spec/export.md is stable, interfaces and libfledge stay experimental. tests/export.sh, tests/export_langs.sh and
  tests/plugins.sh passed on macOS arm64 and x86-64, Linux x64 and arm64, Windows x64 and arm64 in run 50730099556
  (16dec562); Swift is not on the Windows runners. The tests now fail if the frozen client snapshots or ABI numbers change.

## 08. Embedding and sandbox (P0)

- [x] Acceptance: Permissions, FFI bypass, VM isolation, host termination, hot reload; no mandatory caps/watchdogs.
- Workstream: `script-embedding / embed-limits`
- State, 19 Dec: done. tests/embed.sh, embed_limits.sh (permissions, C code refused, separate programs, stopping from the host), embed_script.sh, hot.sh; spec/embedding.md says that no limit is set by default; on this Mac on 3590bfbd, on Linux x64 and arm64 in run 50497222649. On Windows only embed.sh runs. The profiler belongs to stage 21.

## 09. Package security (P0)

- [ ] Acceptance: Public package index, lockfiles, offline use, transitive conflicts, integrity, path traversal and dependency confusion.
- Added 20 Dec: Check index validation, public search and installation by name in a clean project. Test the locked build offline. Live changes still require approval.
- Workstream: `proposed: package-security`
- State, 19 Dec: open. Done: tests/package_security.sh, packages.sh, registry.sh, index_repo.sh, fs_links.sh and package_capabilities.sh; on Linux in run 50497222649. Missing: a green Windows run of them; letter case and Unicode in names; flushing and locks of the package store; a threat model judged by someone other than its author.
- State, 22 Dec: done. The threat model was reviewed by an agent that did not write it (d45b070f; the owner accepted it):
  a git package with index dependencies must name its index (FDG0027), `fledge publish` takes only tracked files of a git
  repository, look-alike names are refused for git packages too (83ec6989). The runs on the release commit belong to 24.
- 23 Dec (rev2 notes, flushing and locks of the package store): done. Locks since 22 Dec (10cf2b76: one `fledge add`
  or build at a time per project, eight at once tested); now each folder that gets a package, a git copy or a lock file
  by rename is flushed (fsync), so a crash cannot leave the rename unwritten. Files are not flushed one by one: on macOS
  that made `fledge add` of a package of 300 files twice as slow (2.8 s instead of 1.3), and a stored package is checked
  against its hash on every use. With the folders flushed it takes 1.39 s instead of 1.32.
- 23 Dec (rev2 notes, deep folders): fs.walk was already without recursion; a folder whose path is longer than the
  system takes (PATH_MAX) is now an error of walk, not a list without its files. fs.remove is without recursion and keeps
  at most 33 folders open, so a tree of 3,000 levels is removed with 64 open files (tests/fs_deep.sh); that takes about
  as long as `rm -rf`. fs.copy stays recursive: its depth is bounded by PATH_MAX and it keeps no folder open while it
  goes down. Windows still removes folders by recursion in std/fs.fdg.
- State, 22 Dec: Windows x64 and arm64 run every package script, the package parts of internal.sh and iface_files.sh too (CI run 50915295412, green there). Names in upper case or with letters outside a-z are refused everywhere with the reason (U+0458, `json`). add, remove, update, fetch and vendor of one project take turns: eight `fledge add` at once had kept one of eight (10cf2b76). Missing: the threat model judged by someone other than its author; these runs on the release commit.
- State, 22 Dec (outside review): the threat model was checked against src/pkg.rs by someone other than its author. Two gaps found and closed (d45b070f): a git package with dependencies of an index must name its index, and `publish` refuses outside git. Also look-alike names of git packages and five statements of the model corrected (83ec6989). Missing: these runs on the release commit.

## 10. Platform acceptance (P0)

- [ ] Acceptance: Clean install and runtime on macOS, Linux and Windows on arm64 and x64. iOS, Android and Web cross-build and runtime.
- Added 20 Dec: Verify the native Windows ARM64 executable and target architecture on an ARM64 runner. Exercise the JIT, interpreter and release build.
- State, 22 Dec (Windows ARM64): native on windows-11-arm. CI run 50754605085 green in windows-arm64 (language, std, graphics) and its install job; tools/install_check.sh checks run, run --interpret, test, build and build --release and the PE machine 0xAA64 of fledge.exe and both programs. Since 5cbdd834 each install job keeps a release evidence record (artifact evidence-install-windows-arm64) for 10.5, and zip, crypto and postgres are tested on ARM64. Missing: these on the release commit.
- Workstream: `mobile-web / ci-main`
- State, 19 Dec: open. Done: the installer, then run, test and a release build on clean runners of Linux x64, Linux arm64, macOS arm64 and Windows x64; the jobs for the Android emulator, the iOS simulator and WebAssembly (all in run 50492599130 of main). Missing: the clean install on Intel Macs, which only release.yml has; a green Windows job of the whole suite.

## 11. Full Metal (P0)

- [ ] Acceptance: Intel and ARM, ownership and selector performance; real scene.
- Workstream: `metal-full / objc-interop`
- 22 Dec: callbacks grow arrays and maps without a leak (4d7505b6, 239bf8b4; `grow` in tests/objc.sh under leaks and ASan). What Objective-C lends a callback is held until it returns (1657dd6d, tests/objc/held.fdg). Prototype for objects a callback never stores: branch claude/lent-wip.
- State, 19 Dec: open. Done: tests/objc.sh on arm64 and, on this Mac, on x86-64 under Rosetta (8ad18a55). Missing: proof on a real Intel Mac with a GPU of its own (Intel or AMD): CI's Intel Macs have only a virtual GPU (Apple Paravirtual device); the real scene (tests/scene.sh) in main.
- 23 Dec: struct results come back through `extern fn` returning a C struct (spec/modules/c.md; arm64, x86-64, Windows in all modes): 1.73 ns against 1.72 in Objective-C (release; it was 3.39). A loop drains its autorelease pool every 64 rounds: autoreleased result 15.6 against 7.8 (it was 26.8). bench/objc/README.md.
- 22 Dec: selector calls measured against Objective-C (bench/objc/README.md): the same 1.66 ns without a struct or object result; struct result 2.23 ns against 1.68 (release; it was 3.39), autoreleased result 23.6 against 7.49 (it was 26.8), whose object is now claimed past the pool (fdg_objc_msg_claim). The rest is the region record and the pool of each round. Also fixed: objc_msgSend declared with several signatures could get doubles in integer registers in release builds (47a09a2a).

## 12. Graphics acceptance (P0)

- [ ] Acceptance: Vulkan, D3D12, WebGPU, WebGL2 and GLES applicable targets; real scenes.
- Workstream: `vk-window / com-interop / js-interop / shaders-gles`
- State, 19 Dec: open. tests/scene.sh draws one real scene on every target and compares it with a reference; it is on claude/real-scene and waits to land. Passed there: Vulkan, D3D12 and WebGPU in run 50493364716; GLES in run 50496725958; the last version for WebGL2 only on this Mac. Missing: the landing and a green run of main. All but Metal ran on software renderers.
- State, 22 Dec: tests/scene.sh is in main (c313cb9b, 4ae5404f) and CI runs it on every push. Green on main in run 50987522907 (7bfdffd5): Metal (macos-arm64), Vulkan on lavapipe (linux-x86-64, linux-arm64), D3D12 on WARP (windows-x64-graphics, windows-arm64-graphics), WebGL2 and WebGPU (wasm), GLES in the Android emulator (android-emulator). Left: the same steps green on the release commit.

## 13. AIVERSE shaders (P0)

- [ ] Acceptance: 1,034 of 1,039 blocks use only features that exist (text search), 5 are left out by the owner's decision; proof by a random sample: 62 drawn blocks ported and valid for every target (HLSL with glslang only), 23 of them compared with the original on Metal; f16, ray query and mesh, plus shader helpers taking buffers.
- Added 20 Dec: Test helpers with read-only and writable buffers, including invalid accesses and bindings. Compare output on supported targets.
- Workstream: `shaders-aiverse`
- State, 19 Dec: open. Done: f16, ray queries, mesh shaders, arrays in structs, mip levels, gradients, depth output, the proof script, texture tables (EXPERIMENTAL; on D3D12 run on WARP in CI since 24 Dec: tests/shaders/dxc.sh, tables and tablefrag). 1,034 of 1,039 blocks use only features that exist (text search); 64 ported, 64 valid, 25 compared with the original on Metal (62 drawn at random, 2 chosen for texture tables; HLSL with glslang only, one not at all). Missing: the proof on the release commit. The criterion is now the one in RELEASE-1.0.md: all needed features but five places, proof by a random sample.

## 14. Runtime performance (P1)

- [ ] Acceptance: All speed tables, cold start, p99, allocator, scaling, energy and shader compile; honest exceptions. Prove JIT index arithmetic before dropping overflow checks.
- Added 20 Dec: For i*n+j prove bounds on both indices and that n*n fits. Otherwise retain checks. Fuzz overflow edges, negative values and invalidated assumptions against checked execution.
- Workstream: `final-tuning / win-*`
- State, 19 Dec: open. Done as measurements: threads (bench/parallel, bench/threads), shader compile time (bench/shaders), latency of http (bench/modules). Missing: all tables on the release commit; tables for cold start, the allocator and energy; a reason for each lost row of bench/LOSSES.md (four have one).

## 15. Memory footprint (P1)

- [ ] Acceptance: Peak memory tables, streaming, zero-copy, RSS floor; no weaker checks. Measure string interning.
- Added 20 Dec: Measure identifiers, equal literals, JSON keys and CSV headers separately. Check lifetime and memory with unique as well as duplicate inputs. Keep beneficial cases.
- Workstream: `memory-footprint / win-*`
- State, 19 Dec: open. Missing: the tables of peak memory on the release commit; the RSS floor; tests/stream.sh and the documentation of streaming; zero-copy is only a proposal.

## 16. Binary size (P1)

- [ ] Acceptance: Program/source size tables and runtime trimming; reproducible measurements.
- Workstream: `win-core / win-*`
- State, 19 Dec: open. Missing: the trimmed runtime (claude/win-core-trial, waits to land: hello 54,216 to 34,088 bytes), the size tables after it, and the missing groups of bench/reproduce.sh (claude/release-gaps).
- State, 22 Dec: the trimmed runtime is done another way, claude/win-core does not land: thread state in one block instead of `__thread` (no data page), trace code only with --trace, and release builds keep only the functions main reaches; hello is 35,128 bytes, three pages of 16 KB as 34,088 was. `build --release --shared-runtime` keeps the runtime in a library next to the program (fib 33,672 bytes, C 33,448). The size tables are measured again (bench/sizes.py; 5 of 125 rows lost). Still missing: the groups of bench/reproduce.sh.

## 17. Compiler scalability (P1)

- [ ] Acceptance: 100k/1M lines, incremental/parallel builds, cache invalidation, import graphs, generics and LSP latency.
- Workstream: `compiler-scale`
- State, 19 Dec: open. Done: tests/scale.sh, tests/build_cache.sh; preliminary numbers in bench/scale (1M lines: check 1.7 s, build after one change 5.5 s, hover 1.9 s). Missing: the run on the release commit, the comparison with C, Rust and Go, a test of unusual import graphs.

## 18. AI-native tooling (P1)

- [ ] Acceptance: context, query, api, impact, verify, fix preview, spec JSON, explain, MCP, AGENTS.md; inventory first. Expand the agent API.
- Added 20 Dec: Use the inventory to define the new operations and JSON contract. Verify CLI and MCP parity on multi-file programs, including errors and read-only defaults.
- Workstream: `proposed: ai-tooling`
- State, 19 Dec: open. Done: context, query, api, impact, verify, fix --preview, spec --json, explain, MCP, AGENTS.md (tests/agents.sh, explain.sh, spec.sh, devtools.sh; on Linux in run 50497222649). Missing: only the inventory, release-1.0-rev2/INVENTORY.md on claude/release-gaps.

## 19. AI benchmark (P1)

**Moved to 1.x (the owner, 19 Dec). Does not block 1.0.**

- [ ] Acceptance: Matched tasks/model/budget across Fledge, Rust, Go, Python, TS, C++, Zig; tokens, first-pass, repairs, time, hallucinations, cost, regressions.
- Workstream: `proposed: ai-benchmark`
- State, 19 Dec: moved to 1.x by the owner (19 Dec).
- State, 23 Dec: two trials on branch claude/ai-bench (9 tasks x 7 languages, Claude Code subagents): every language
  solved all, Fledge one task after one repair. Fledge's code is the third shortest; its thinking is 2.0–2.7 times that
  of Rust, Go, Python, TS and C++ (Zig's is as long), where SPEC.md did not give a tool at hand
  (bench/ai/results/analysis-1.md there). SPEC.md now names the collections, the shared nested arrays, compound
  assignment on items and the shortest forms of what is missing.

## 20. AIVERSE demo (P1)

**Moved to 1.x (the owner, 19 Dec). Does not block 1.0.**

- [ ] Acceptance: 1M entities, 10k scripts, jobs, SIMD, stable RSS, hot reload, C++, networking, serialization, graphics and debugger; no full port.
- Workstream: `proposed: aiverse-acceptance`
- State, 19 Dec: moved to 1.x by the owner (19 Dec).

## 21. Developer tools (P1)

- [ ] Acceptance: LSP/DAP, init, doctor, fmt check, lint, test filter, coverage, profiling, JSON reports and completion; inventory first.
- Workstream: `editor / debugger; proposed: devtools`
- State, 19 Dec: open. Done: init, doctor, lint, fmt --check, test filter, coverage, completion, LSP and DAP (tests/devtools.sh, lsp.sh, debug.sh, fmt.sh; on Linux in run 50497222649). Missing: the profiler (claude/dev-tools-profiler) and the inventory (claude/release-gaps).
- State, 22 Dec: `fledge profile` is in main (spec/profile.md, tests/profile.sh), and the inventory is release-1.0-rev2/INVENTORY.md. Its files open in speedscope.app (`-o x.json`) and, since 22 Dec, in Perfetto and the Chrome trace viewer (`-o x.trace.json`); both were loaded by hand on 22 Dec. Left: a run of tests/devtools.sh, profile.sh, lsp.sh and debug.sh on the CI of the release commit.

## 22. Documentation and site (P1)

- [ ] Acceptance: Searchable docs, playground, migration guides, FDG coverage, compatibility and changelog.
- Workstream: `site / docs-from`
- State, 19 Dec: open. Done: 11 migration guides (tests/fix_from.sh), an entry for every code (tests/explain.sh), COMPATIBILITY.md (tests/spec.sh). Missing: the site with search and playground (claude/site-bench, waits to land) and a check of the published pages; the last reading of CHANGELOG.md.
- State, 22 Dec: CHANGELOG.md read through against main: a doubled entry and a moved fix removed, Windows arm64, threads as a preview, rename and query type, the package changes. Read the 1.0 section once more on the release commit.

## 23. Release engineering (P0)

- [ ] Acceptance: Clean runner install, six desktop archives, SHA256, macOS signing/notarization, reproduce.sh.
- Added 20 Dec: Add the Windows ARM64 archive and checksum. Require native build and clean installation in the rehearsal and the tag run.
- State, 22 Dec (Windows ARM64): release.yml run 50607980467 on main (ae084d49) green with build, test (language, std, graphics) and install of aarch64-pc-windows-gnullvm.
- Workstream: `release-extras / release-eng`
- State, 19 Dec: open. Done: release.yml builds five archives with SHA-256 and installs each on a clean runner. Missing: a green rehearsal on main (its four runs were on a branch, none green); a step that signs and notarizes the macOS programs, which needs the owner's Apple account; bench/reproduce.sh run whole.

## 24. Final acceptance (P0)

- [ ] Acceptance: All criteria evidenced on exact release SHA; full tests, clean benchmarks, readiness report, explicit owner approval before tag/publish.
- 24.2 (the owner, 22 Dec): the benchmarks are measured on the release commit and every lost row is reported in
  bench/LOSSES.md with its reason; winning or tying every row is no longer a condition of the tag. Rows still lost go to 1.1.
  `python3 bench/losses.py --require-first --allow-ties` shows how far that goal is.
- Workstream: `proposed: release-acceptance`
- State, 19 Dec: open. Closes last, on the release commit: the suite on every platform, the benchmarks on a quiet Mac, the readiness report, the owner's yes. tools/release_evidence.py and ACCEPTANCE.json are in main.
- 23 Dec (rev2 notes, evidence from CI artifacts): done. A record of `run` may name the artifact of a CI run that
  holds it; release_evidence.py downloads it with `gh` and checks that the run is of the checked commit
  (tools/test_release_evidence.py). release.yml is unchanged, the step is in RELEASE-1.0.md.
- 24.5, 22 Dec: PREVIEW = True stays until the release commit; release.yml refuses the tag of a final version while it is set (tests/site.sh checks that step). Setting it to False goes into the release commit with the owner's go-ahead, since the site deploys on every push to main.
- 24.6, 22 Dec: in the release commit, after the version number changes, run tools/order.sh again (and tools/order_interp.sh
  once claude/interp-lite is in main) and commit tools/fledge.order, then check the peak memory of hello
  (bench/hello). The version is part of the names of functions, so an order file of the old version silently stops working.

## Integration update, 20 December

The notes below update the 19 December entries. The checkboxes still require evidence on the release commit.

- 01, 23, 24. [Manual CI](https://github.com/chromealex/fledge/actions/runs/50603774110) and the
  [archive trial](https://github.com/chromealex/fledge/actions/runs/50607980467) passed on ae084d49.
  All six targets built and installed. Rerun both workflows on the release commit.
- 04, 11. PostgreSQL releases closed pools and rejects stale handles. The
  [growth list](../tests/growth_known.txt) is empty for all three modes.
  Local checks removed all 1,482 entries present at `17664c7d`. By `d2257e23`, the list had
  shrunk by 1,076 entries. Known callbacks, unused fresh SQLite queries and independent
  local overwrites removed 46 more. Replacing a field of a fresh private local in a counted loop removed
  another 40, and a direct setter removed 40. The setter shortcut is disabled during hot reload.
  Both interpreters reclaimed discarded pushes in all 40 [stack cases](../tests/growth.py), preserving
  the buffer when it grew.
  Independent [global assignments](../spec/globals.md#memory) removed 40 further entries in fixed
  interpreter code, including a generated JSON reader with private scratch space.
  Another 40 cases passed for periodic writes to a private array. The [interpreter rules](../spec/memory.md)
  retain the last full period of writes, even when the last pass ends partway through the array.
  Writes to a field or cell of a fresh element removed 80 more entries.
  Periodic writes to private maps and bounded queues removed the last 80. The initial storage and
  the last live entries survive. A [private callback field](../tests/rounds/frame_value.fdg) now
  stays flat in both interpreters and native builds. The growth suite now covers 840 cases.
  [Replacing text through a call](../tests/rounds/frame_replace.fdg) also stays flat in all five modes
  for a leading update followed by a calculation that keeps nothing.
  [Isolated callbacks](../tests/rounds/isolated.fdg) stay flat in both interpreters and native builds.
  In AWFY Richards, each new scheduler can reuse the previous scheduler's memory.
  [Scalar inputs](../tests/rounds/isolated_scalar.fdg) also allow reuse. The rounds test now
  checks both interpreters on these two programs, as well as a release build.
  For [text inputs](../tests/rounds/isolated_text.fdg), a loop can retain all 40,000 scores while
  the scoring function frees its private arrays on return.
  Check system callbacks and long-running servers separately.
- 06. [Array initialization](../spec/values.md) distinguishes new slots from explicit sharing. The
  [memory tests](../tests/memory/fresh_grid.fdg) and [growth checks](../tests/growth.py) cover repeated
  grid replacement. Preserve aliases and calls when extending the interpreter checks.
- 06. [Integer modes](../spec/numbers.md#checked-and-unchecked) are experimental. Named C exports can
  keep their existing symbols. Test local choices of named mutators across assignments and loop iterations.
- 05, 06. [Cooperative cancellation](../spec/concurrency.md#cooperative-cancellation) and
  [tagged C handles](../spec/modules/c.md#a-thread-safe-c-library-experimental) have local tests.
  A cancellation request does not interrupt a blocking call. [Parallel row fills](../spec/concurrency.md#rows-changed-in-place)
  check for repeated rows in the selected range. Only a direct call on a row of numbers or booleans is supported.
  The fixed module and parallel access checks are in main. [Invariants](../spec/contracts.md) now follow
  immutable names of functions, indexed parameters and standalone push, insert, remove, pop and reverse.
  The owner is captured before a later operand can replace the selected item. Check unknown closures,
  escaped containers and nested changes to the length. A standalone sort with a key or inline
  comparator keeps the checks in stable order. Direct named comparators still need coverage.
- 07, 08. C11 clients check the exported functions. The experimental
  [interface adapter](../spec/interfaces.md#vtables-and-plugins) checks the version, method table and lifetime
  of native plugins. A C++ provider tests an independent declaration of the ABI. Repeat tests/plugins.sh and
  tests/export.sh on the release platforms before the ABI freeze. The context test runs without pthreads.
- 09. The [public index](https://github.com/chromealex/fledge-index/tree/main/packages) has slug and
  four standalone modules. [Offline tests](../tests/packages.sh) verify a vendored project from an earlier
  build. Locked fetch preserves its lock file and rejects changes in a transitive dependency.
  Run `python3 tools/check_public_packages.py` with the release compiler to check
  search, version resolution, source hashes and both builds with only vendored dependencies.
- 13–15. Shader helpers take buffers. The JIT checks bounded index arithmetic against the other modes.
  The [interning trial](../bench/intern/README.md) saved memory on repeated names. Unique data took more
  CPU time and memory in all four cases. Keep the trial caches out of default builds.
- 17. The import graph test covers a cycle of 151 modules, a shared generic and edits with a warm cache.
- 18, 22. Dependency queries work in the CLI and MCP. Rebuild the docs and check the published site on the final commit.

## Decisions of 21 December

The owner's decisions of 21 Dec, word for word in HANDOFF.md, change these stages:

- 23, 24. The release is a git tag only. Signing and notarization (23.2) move to 1.x; nothing is published.
  The archives are still built, tested and installed by release.yml on the tag (23.1, 24.4).
- 24.2 changed on 22 Dec (see the decisions of 22 December): the tag no longer waits for every comparison.
- 10, 11, 12. WARP, software renderers and phone emulators are enough. Intel Macs are checked on CI's Intel runners
  and under Rosetta; no Intel Mac with its own GPU is needed.
- 04. The third step of memory is in 1.0, due 28 Dec.
- 05, 06. Threads stay preview in 1.0; stable in 1.x after the complete sharing check and the runs on 1 to 128 threads.
- 07. C ABI 1 is frozen (22 Dec: the owner promises only the core for 1.x, so the C ABI is experimental: ABI 1 and its check stay, a change gives a new number). The short forms of spec/short.md are in 1.0. @verify goes to 1.1 (claude/verify).
  No own ChaCha20.

## Decisions of 22 December

The owner, 22 Dec 08:30 UTC: «Срок - давай сделаем что можем без сдвига, остальное в 1.1».

- The tag stays on 3 to 5 January. What is not ready by then goes to 1.1.
- 24.2: winning or tying every benchmark row is no longer a condition of the tag; lost rows are reported with a reason.
- Deadlines: risky changes (compiler, runtime, memory, object layout, maps) in main by the end of 28 Dec; all other work
  by the end of 30 Dec. From then on only repairs, the random tests (24 hours, and 4 hours of http and websocket) and the
  release commit.
- Added to 1.0 on 22 Dec: async handlers with coroutines, the light interpreter, compact objects (steps 1 and 3 of them
  went to 1.1 the same day), structs from extern fn, additions to `random`, and the algorithm packages (`grid`, `random`,
  `graphs`, ...). Each of them is in 1.0 only if it is in main by its deadline above.

## Execution and dependencies

Run 01–05 immediately; freeze semantics and ABI (06–08) before final compatibility acceptance. Run 09–22 concurrently where independent, integrating against current main. Stage 23 can prepare artifacts early; stage 24 follows all other stages. Each stage records architecture/API, changed files, tests, limitations and next steps. Use claude/* branches, no force push, full green suite before merge. No tag or publication without owner approval.

## Release boundaries

On 20 Dec the owner brought the 1.1 work into 1.0 except the compiler written in Fledge.
The new checks in the stages above are required before the tag. The updates dated 19 Dec describe the earlier build.
Stages 19 and 20 remain in 1.x. Porting the full AIVERSE engine follows 1.0.

1.1 keeps the compiler written in Fledge. 1.2 adds platforms (including proposed RISC-V) and distributed
compilation. 1.3 covers GPU compute. 1.4 covers whole-program optimization and PGO.

1.1 also gets a smaller layout of data (moved there on 22 Dec, when the owner kept the date of 1.0). Peak memory of
prototypes made by hand in generated C, 28 threads, M3 Ultra, 22 Dec: ptree 20 took 110 MB on main.

1. `T?` of a struct, array, map or text as a pointer that is null for `none`, not a block of 16 bytes: ptree 76-83 MB,
   about 52 with small chunks for each thread. All modes, the descriptors of copies and frees in runtime.c and
   src/own.rs change: a value and its `T?` are then one block, so a mistake frees it twice. Needs ASan, the
   fuzzers, tests/export/abi-v1 (C ABI 1 converts `T?` at the border) and a landing of its own. `ptr` and `T??`
   keep the old form.
2. A struct literal of `none`s only, of a type that the program never writes to, as one constant: ptree 33 MB (Rust
   34-36 in the same minutes). Say so next to the tables; where the rules of a benchmark ask for each node to be
   allocated (binarytrees), allocate it or mark the row.

DeltaBlue and Havlak use `T?` too and were not measured.

1.1 also gets a faster start of `fledge shader` (decided 24 Dec). At load 6, 24 Dec, it took 4.8-5.2 ms to MSL and
3.7-4.3 ms to SPIR-V, against naga's 3.8-4.0 ms for WGSL; checking `pbr` takes 0.7 ms of that and writing its SPIR-V
0.4 ms, so the rest is starting the process (bench/shaders/README.md, bench/losses-notes.md).

1.1 also makes the check and the fast build of very large programs quicker again. A program of 1M lines (bench/scale)
builds in 4.8 s, 2.8 s with the compiler of 18 December, on the same machine in the same minutes: the passes added since
run on one thread. What is left for 1.1: the facts about memory (src/fast.rs with src/links.rs and src/own.rs), about
0.5 s, and the checks of parallel code (src/check/conc.rs, src/check/shared.rs), about 0.4 s. Both share state between
functions and repeat until nothing changes, so they need more than a thread for each function.

Breaking changes wait for 2.0.

1.1 also gets the helpers that the AI benchmark of 23 Dec missed (stage 19; SPEC.md shows how to write each meanwhile):
`repeat(s, n)`, `pad_left(s, n, c)` and `pad_right`, `fields(s)` (split on any whitespace, no empty parts), and
`is_digit(c)`, `is_alpha(c)`, `is_space(c)` on a byte. Two of its findings change the language and need their own
decision: format specs in `$"..."` (width, zero padding, fixed decimals: `{n:02}`, `{f:.2}`), and an empty literal
whose type follows from its first use, so that `let out = []` works.

1.1 also gets a struct made from its values in the order of its fields (the owner, 28 Dec): `Vec(a.x-b.x, a.y-b.y, a.z-b.z)`
next to `Vec { x: a.x-b.x, y: a.y-b.y, z: a.z-b.z }`. Nothing of it is in 1.0, and the form with names stays.

- Tokens (o200k, as in the benchmarks): this line takes 23 with names, 17 in braces without them and 16 as `Vec(...)`. Over
  whole programs a rough estimate is 1% in bench/, 2% in examples/ and at most about 8%, in nbody. It comes from a regular
  expression that saw only literals on one line: measure again before the work starts.
- Why not braces: `Vec { x, y }` already means `Vec { x: x, y: y }`, so `Vec { y, x }` could be read in two ways.
- The risk: without names, two fields of one type are easy to swap, and so they are when somebody changes the order of the
  fields in the struct. The compiler sees neither. Decide with the design whether it warns.
- It breaks no program that exists, so it can come in 1.x.

1.1 also lets a function of one value leave out its result type (the owner, 28 Dec): `fn add(a: Vec, b: Vec) = Vec { .. }` gives
a Vec. A function with a body in `{ }` still writes `-> T`: there the type would hide in the body, and a change of a
`return` could change it without a word.

- Tokens: `-> Vec` takes 2 of the 10 of a header. Without the type everywhere, a rough estimate is 1.6% in bench/ and 3% in
  examples/; with this form only, less. Measure before the work starts.
- A function that calls itself will often still need its type.
- Compatibility, tried on dd75e636: in 1.0 `fn f() = g()` compiles when `g` gives an int. The value is dropped and `f` returns
  nothing (spec/short.md, which is stable). When `f` returns an int instead, three kinds of programs that 1.0 accepts would
  stop: `f` passed as a `fn()`, `f` in an `impl` of an interface whose function returns nothing, and `fn main() = g()`. A
  plain call `f()` stays fine. `fn f(x: int) = x*x` is an error in 1.0 (FDG0008), so there the type can be inferred freely.
- Open, for the owner before the freeze: make `= call` without `-> T` an error in 1.0 when the call gives a value. Without that,
  1.x has to keep such functions as they are, and only values that are not calls can have their type inferred.

## Packages of algorithms after 1.0

packages/ holds algorithm libraries of the engine rewritten in Fledge (MIT). What is not in main by the end of 30 December
goes to 1.1, and so do these, which nobody has begun (lines of C++, headers and sources without the GPU twins):

- what geometry/mesh (cutting and breaking meshes, in main on 22 Dec) left out: convex decomposition, the convex hull
  and oriented box of a piece, random points inside a solid, limits on the number of triangles and pieces
- puzzles (match-3, flood fill, sliding, Sokoban, constraints): 1,500
- the rest of the spatial indexes: exact Delaunay triangulation (230) and tetrahedra (530), sparse voxel octree (180), triangle
  BVH (190), octree (110), jump flooding (160), distance fields of meshes (180), visible sets (320), convex parts (170)
- sharing power in a graph (180), recorded time series (150), deltas of snapshots for a network (140)

Terrain, erosion, snow and sound depend on the engine and are not planned.

## Schedule

After the owner's decision of 22 Dec (the tag stays on 3 to 5 January):

| When | What |
|---|---|
| 22–23 Dec | CI on main green again; native Windows ARM64 |
| by 28 Dec | memory steps 2 and 3, sharing checks, `std` in internal/, all other work in main |
| end of 28 Dec | risky changes in main: compiler, runtime, memory, object layout, maps |
| end of 30 Dec | all other work in main; what is not there goes to 1.1 |
| 31 Dec | the freeze; bench/final.sh (8 to 9 hours) and CI on the frozen commit |
| 31 Dec – 2 Jan | 24 hours of random tests (tools/difffuzz/final.py) and 4 hours of http and websocket, without a finding; only repairs |
| 2–3 Jan | the evidence (`release_evidence.py check`) and the readiness report (24.3), lost benchmark rows with reasons |
| 3–5 Jan | the owner's yes, then the tag v1.0.0 and its release run (24.4) |

The owner's decision of 22 Dec: the tag does not move; what is not ready goes to 1.1. On 22 Dec 417 of 1,228 rows were lost.
A finding in the final random tests or a red run on the frozen commit is repaired before the tag.
