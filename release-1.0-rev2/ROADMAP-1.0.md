# Fledge 1.0 — Revision 2 roadmap

Approved 18 December 2026. Companion: [release criteria](RELEASE-1.0.md). All 24 stages are in scope; P0/P1 denotes sequencing priority, not permission to omit P1. Existing requirements remain binding. Branch names below are existing assignments from HANDOFF.md or explicitly proposed names, not claims that new branches exist.

## 01. Merge batch 3 (P0)

- [ ] Acceptance: Integrate existing branches; full suite green on exact head.
- Workstream: `merge-batch3`
- Evidence: pending (implementation, tests, commit, handoff).

## 02. JIT crash fixes (P0)

- [ ] Acceptance: Resolve parallel recursion SIGILL; retain regression tests.
- Workstream: `hardening`
- Evidence: pending (implementation, tests, commit, handoff).

## 03. Differential fuzzing (P0)

- [ ] Acceptance: 24h clean campaign; four execution modes agree; HTTP/WebSocket fuzz; C UB checks.
- Workstream: `hardening`
- Evidence: pending (implementation, tests, commit, handoff).

## 04. Memory safety (P0)

- [ ] Acceptance: Sanitizers where supported; lifetime, FFI, closure and long-running leak tests.
- Workstream: `memory-footprint`
- Evidence: pending (implementation, tests, commit, handoff).

## 05. Concurrency safety (P0)

**Task cancellation moved to 1.1 (the owner, 19 Dec).**

- [ ] Acceptance: Document memory model; atomics, races, nested parallel, cancellation, errors; 1–128 threads.
- Workstream: `ecs-concurrency`
- Evidence: pending (implementation, tests, commit, handoff).

## 06. Language semantics freeze (P0)

- [ ] Acceptance: Stable/experimental classification; numeric edge cases, SIMD, aliasing and deterministic compilation.
- Workstream: `spec-freeze`
- Evidence: pending (implementation, tests, commit, handoff).

## 07. Native ABI (P0)

**Experimental in 1.0, stable in 1.1 (the owner, 19 Dec).**

- [ ] Acceptance: ARM64/x64 calling conventions, layout, callbacks, ownership, versioning and C++/Rust/Swift/C#.
- Workstream: `c-export`
- Evidence: pending (implementation, tests, commit, handoff).

## 08. Embedding and sandbox (P0)

- [ ] Acceptance: Permissions, FFI bypass, VM isolation, host termination, hot reload; no mandatory caps/watchdogs.
- Workstream: `script-embedding / embed-limits`
- Evidence: pending (implementation, tests, commit, handoff).

## 09. Package security (P0)

- [ ] Acceptance: Lockfiles, offline, transitive conflicts, monorepo, integrity, path traversal and dependency confusion.
- Workstream: `proposed: package-security`
- Evidence: pending (implementation, tests, commit, handoff).

## 10. Platform acceptance (P0)

- [ ] Acceptance: Clean install and runtime on macOS/Linux arm64/x64, Windows x64; iOS/Android/Web cross-build and runtime.
- Workstream: `mobile-web / ci-main`
- Evidence: pending (implementation, tests, commit, handoff).

## 11. Full Metal (P0)

- [ ] Acceptance: Intel and ARM, ownership and selector performance; real scene.
- Workstream: `metal-full / objc-interop`
- Evidence: pending (implementation, tests, commit, handoff).

## 12. Graphics acceptance (P0)

- [ ] Acceptance: Vulkan, D3D12, WebGPU, WebGL2 and GLES applicable targets; real scenes.
- Workstream: `vk-window / com-interop / js-interop / shaders-gles`
- Evidence: pending (implementation, tests, commit, handoff).

## 13. AIVERSE shaders (P0)

- [ ] Acceptance: all 1,040 blocks (1,028 on 19 Dec, see experiments/aiverse/README.md); f16, ray query and mesh.
- Workstream: `shaders-aiverse`
- Evidence: pending (implementation, tests, commit, handoff).

## 14. Runtime performance (P1)

- [ ] Acceptance: All speed tables, cold start, p99, allocator, scaling, energy and shader compile; honest exceptions.
- Workstream: `final-tuning / win-*`
- Evidence: pending (implementation, tests, commit, handoff).

## 15. Memory footprint (P1)

- [ ] Acceptance: Peak memory tables, streaming, zero-copy, RSS floor; no weaker checks.
- Workstream: `memory-footprint / win-*`
- Evidence: pending (implementation, tests, commit, handoff).

## 16. Binary size (P1)

- [ ] Acceptance: Program/source size tables and runtime trimming; reproducible measurements.
- Workstream: `win-core / win-*`
- Evidence: pending (implementation, tests, commit, handoff).

## 17. Compiler scalability (P1)

- [ ] Acceptance: 100k/1M lines, incremental/parallel builds, cache invalidation, import graphs, generics and LSP latency.
- Workstream: `compiler-scale`
- Evidence: pending (implementation, tests, commit, handoff).

## 18. AI-native tooling (P1)

- [ ] Acceptance: context, query, api, impact, verify, fix preview, spec JSON, explain, MCP, AGENTS.md; inventory first.
- Workstream: `proposed: ai-tooling`
- Evidence: pending (implementation, tests, commit, handoff).

## 19. AI benchmark (P1)

**Moved to 1.x (the owner, 19 Dec). Does not block 1.0.**

- [ ] Acceptance: Matched tasks/model/budget across Fledge, Rust, Go, Python, TS, C++, Zig; tokens, first-pass, repairs, time, hallucinations, cost, regressions.
- Workstream: `proposed: ai-benchmark`
- Evidence: pending (implementation, tests, commit, handoff).

## 20. AIVERSE demo (P1)

**Moved to 1.x (the owner, 19 Dec). Does not block 1.0.**

- [ ] Acceptance: 1M entities, 10k scripts, jobs, SIMD, stable RSS, hot reload, C++, networking, serialization, graphics and debugger; no full port.
- Workstream: `proposed: aiverse-acceptance`
- Evidence: pending (implementation, tests, commit, handoff).

## 21. Developer tools (P1)

- [ ] Acceptance: LSP/DAP, init, doctor, fmt check, lint, test filter, coverage, profiling, JSON reports and completion; inventory first.
- Workstream: `editor / debugger; proposed: devtools`
- Evidence: pending (implementation, tests, commit, handoff).

## 22. Documentation and site (P1)

- [ ] Acceptance: Searchable docs, playground, migration guides, FDG coverage, compatibility and changelog.
- Workstream: `site / docs-from`
- Evidence: pending (implementation, tests, commit, handoff).

## 23. Release engineering (P0)

- [ ] Acceptance: Clean runner install, five desktop archives, SHA256, macOS signing/notarization, reproduce.sh.
- Workstream: `release-extras / release-eng`
- Evidence: pending (implementation, tests, commit, handoff).

## 24. Final acceptance (P0)

- [ ] Acceptance: All criteria evidenced on exact release SHA; full tests, clean benchmarks, readiness report, explicit owner approval before tag/publish.
- Workstream: `proposed: release-acceptance`
- Evidence: pending (implementation, tests, commit, handoff).

## Execution and dependencies

Run 01–05 immediately; freeze semantics and ABI (06–08) before final compatibility acceptance. Run 09–22 concurrently where independent, integrating against current main. Stage 23 can prepare artifacts early; stage 24 follows all other stages. Each stage records architecture/API, changed files, tests, limitations and next steps. Use claude/* branches, no force push, full green suite before merge. No tag or publication without owner approval.

## Release boundaries

1.1: plugins/vtables, public registry, expanded AI API, Windows ARM64. 1.2: additional platforms (including proposed RISC-V), distributed compilation. 1.3: GPU compute. 1.4: whole-program optimization/PGO. 2.0: breaking semantics only if needed. Full AIVERSE port follows 1.0.

## Schedule

Original target: 22 December ±1 day, subject to acceptance. Expanded scope planning estimate: RC 3–5 days, stable public release 10–20 days, production-ready AIVERSE integration 20–40 days; not commitments. Re-estimate after inventory and CI. No fabricated benchmark wins or reduced safety checks.
