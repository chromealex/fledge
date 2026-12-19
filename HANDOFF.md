# Fledge 1.0: handoff (19 Dec 2026, 11:40 MSK)

The state of the 1.0 effort, for whoever picks it up: what's in main, what's running, the plan and dates, the
owner's decisions, what waits on the owner, the rules, and how to resume. The detailed task list is
`RELEASE-1.0.md`; the work queue and code assignments are `~/Projects/fledge-wt/QUEUE.md`.

## Update, 19 Dec 11:40 MSK: everything goes into main (wins over anything below)

The owner, 19 Dec 11:32 MSK: merge the branches into main and do everything in main. So:

- **Landing:** every agent keeps its own worktree, and puts each finished step into main with
  `~/Projects/fledge-wt/land`: one landing at a time, rebase or merge onto origin/main, build, `fast-tests` (tests/ok in
  three modes and the quick shell tests, about 4 minutes), then a push, never forced. Nobody pushes to main another way.
  Full runs on branches are over.
- **After landing:** the hardening agent runs the whole tests/run.sh on main all the time, watches CI there and sends
  each failure to whoever caused it. final-tuning watches main's speed. If main breaks, the repair comes before new work:
  `/tmp/fledge-land/BROKEN` says what, `land --fix` lands the repair. `/tmp/fledge-land/log` lists the landings.
- **Order:** merge batch 3 with the fix for small optional values in channels, the package checks, rev2
  (claude/merge-rev2), and every other finished branch as it gets ready.
- **Still only with the owner's written go-ahead:** tagging v1.0.0, publishing, signing for release, downloads.
- **1.0 is expected on 28-31 Dec.** Before it: a 24 h fuzz without findings on the final commit, final benchmarks on a
  quiet machine, a readiness report.

Decisions since the last update (the owner, 19 Dec):

- Compile errors in 1.0: a package that uses a capability it does not declare; a function that changes shared captured
  data or globals handed to another thread, an HTTP handler or a job; an index that is always out of range.
- D3D12 bindings are made from Microsoft's windows-bindgen 0.66.0 (MIT or Apache-2.0), not from the Windows SDK package.
  The three WebGL/WebGPU IDL files stay, with their licence texts.
- Rattle: the note under the README's token tables (its counts would equal Rust's) is all that 1.0 has. The Linux VM and
  the table of mistakes found come after the release (see Deferred).
- A warning for loops that read past the end of their array (`a[i+1]` in the last round) goes into 1.0. `main` stays as
  it is: no rule that it must declare failure.
- The agent skill (PR 1) is in main.

Corrections: AIVERSE's shaders, counted on 19 Dec: 1,034 of 1,039 blocks use only features that exist (text search); 64 ported, 64 valid, 25 compared with the original
on Metal. 62 of the ported blocks were drawn at random; 2 were chosen for texture tables, which came later, are EXPERIMENTAL
and have not been run on D3D12. HLSL is checked with glslang only, and for one block (a ray query) not at all. The other 5
blocks are left out by the owner. For 1.0 (the owner,
19 Dec) a random sample of 60 ports is the proof, about ten of them compared with the originals; the rest comes when AIVERSE
moves to Fledge, after 1.0.
The older list of gaps (18 Dec, about 847 of 1,040): Missing: automatic mip level,
arrays in uniform and storage structs, fragment depth, gradients and bias, texture tables, pointers in buffers, GPU-encoded
draws. They are being added (claude/shaders-aiverse). Published GPU times and token counts of the real shaders come from
older ports and are being measured again.

## Update, 19 Dec 10:20 MSK (older)

- All agents stopped on 18 Dec in the evening on a usage limit and were resumed on 19 Dec at 10:05, so the ETAs below
  are about 16 hours out of date. The 22 Dec target is off; a new date follows once batch 3 is in main and the fuzz
  findings are triaged.
- **Plan:** release-1.0-rev2/ (RELEASE-1.0.md and ROADMAP-1.0.md) is the plan for 1.0. Where it contradicts an older
  document, the owner's decisions in this file win.
- **rev2** (origin/rev2, the owner's second line of work, about 335 commits) is merged into main after merge batch 3
  and a full test run, by `claude/merge-rev2` only. Its HANDOFF-PERF notes say that tests and measurements were
  deferred, so no losing row counts as closed until it is measured. The review goes into bench/REV2-REVIEW.md.
- **Streaming loops:** the owner chose `for r in q { ... }` over any value whose module has `next(q) -> T?`
  (claude/win-data).
- **Fuzzing:** campaign camp9 found 10 cases (4 in programs, 6 in the language server); being triaged.
- **CI on main:** Linux passes; macOS fails tests/debug.sh; the Windows job was cancelled (claude/ci-main2).
- **Correction:** the cause of the FSR EASU loss is not known. Inlining helpers did not fix it (4K: 0.727 vs 0.632 ms).

### Who owns what, once rev2 is in main

The owner handed the rev2 work to this team on 19 Dec (07:05 UTC). Nobody pushes to a module they don't own; changes
go through main. csv, json, zip and fs are tuned again only after rev2 is merged, on top of its versions.

| owner | modules |
|---|---|
| win-data | csv, fs, sqlite, postgres, collections, regex, log, time, cli, http, mail, websocket, llm, jobs, process; `for r in q` |
| win-crypto | json, zip, crypto, encoding, config, unicode, random |
| win-media | image (with vendor/stb), audio, window, terminal |
| win-core | program size, runtime start-up variants, generics, threads, math, vector, points, C calls |
| memory-footprint | memory model in src/own.rs and src/runtime.c, string representation |
| final-tuning | main tables, shader tables |
| script-embedding | src/embed.rs, the embedding API and its limits |
| merge-rev2, then to be assigned | package integrity checks (src/pkg.rs), profiler, release evidence tools |
| hardening | tools/difffuzz and fixes for what it finds, in any module |

src/check.rs, src/cgen.rs, src/clif.rs, src/runtime.c and src/lsp.rs are shared: small separate commits, through main.

## Main

`main` at the commit that adds this file. The last code merges:

| commit | what |
|---|---|
| c9d67d9 | merge batch 2: tokens-2 syntax, packages + registry, permissions, globals and conditional compilation, contracts, reflect + prop tests, Vulkan module, debugger (build -g, DAP), freeing replaced values in long-lived data, Windows networking and LSP, installers and release workflow, CI fixes (explain, snapshot, CRLF, postgres), fs.write/fs.append. Full `tests/run.sh` passed. |
| bccb8e2 | tn_par_for empty-range fix |
| 4dea278 | FDG0017, FDG1022 entries, `hot` topic, on top of: editor, aiverse-gap, spec-freeze, docs-from, snapshot, explain, wasm, hot-reload, bench-zero |
| 2cfd6bd, 5c666ad | RELEASE-1.0.md: site, compatibility, reproducible benchmarks, macOS signing; then every table, memory, size, full Metal and AIVERSE shaders back in 1.0 |

Main's CI was red on explain/snapshot/lsp (Windows); the ci-main and lsp-windows fixes are in c9d67d9. Check the
first CI run on c9d67d9 or later before trusting it.

## Merge batch 3 (running)

Branch `claude/merge-batch3`, worktree `/Volumes/KINGSTON/fledge-wt/merge-batch3`, from c9d67d9. Order:
hardening → mutable-value-structs → interfaces → compiler-scale → final-tuning (6873cb8) → c-export (98c8168) →
shaders-gles → shaders-real → js-interop → mobile-web (rename its src/bind.rs to src/bind_c.rs) → com-interop →
objc-interop → vk-window → embed-limits + script-embedding → ecs-concurrency (bf1b101) → bench-langs,
bench-public, bench-parallel, shaders-slang (7c6c704). **memory-footprint is excluded** (it conflicts with main's
long-lived memory; its owner is merging main first). ETA ~3–4 h from 16:45 MSK. When it reports: check that
origin/main is an ancestor, check that the full run passed on the head (or only docs changed after), then
fast-forward main (`git push origin origin/claude/merge-batch3:refs/heads/main`) and push the same to
`claude/project-thread-40oem9`.

## Agents running (each on its own branch `claude/<name>`)

Worktrees are in `~/Projects/fledge-wt/<name>` (older ones) or `/Volumes/KINGSTON/fledge-wt/<name>` (new ones).

| name | what | status / ETA |
|---|---|---|
| merge-batch3 | batch 3 above | ~3–4 h |
| hardening | 24h differential fuzz (`tools/difffuzz`), 11 bugs fixed so far (4845ef9) | campaign camp9 runs until ~11:30 MSK 19 Dec; open: JIT SIGILL ~1/16 on endless recursion in `parallel` |
| final-tuning | speed rows of the main tables + shaders; dyld start-up fix | rows 1–4 ~6–8 h, 5–7 another 6–8 h |
| win-core | memory + size of the main tables, generics, threads, flagship, math/vector/points/c; base runtime size; std JIT compile cache; bench/jobs ring + hist | plan pending |
| win-media | image, audio, window, terminal (44 rows) | first results ~2–3 h |
| win-crypto | json, zip, crypto, encoding, zip, json, config, unicode, random (82 rows); HW SHA-256 | ~3 h for crypto |
| win-data | csv, fs, sqlite, postgres, csv, collections, regex, log, time, cli, http, mail, websocket, llm, jobs, process, fs (121 rows); streaming APIs approved: sqlite/postgres query+next+stop, regex scan+next+count, fs.lines, csv refill in C | first memory rows ~4–6 h |
| memory-footprint | runtime-wide memory: merging main and unifying its keep calls with main's Keep::drops (keep fix 48be1fc for the config leak), then zero-copy string views, RSS floor ~1.3 MB, interpreter memory | merge ~2–3 h |
| metal-full | ObjC on x86-64 (Rosetta + macos-13 CI), automatic ownership (`objc.id`, experimental), fast selectors | ~5–6 h |
| objc-interop | per-call-site selector cache (7.2 ns → ≤ 2.5 ns) | running |
| shaders-aiverse | AIVERSE shaders 980 → 1040: f16 (45), ray query (14), mesh (1) | ~10–12 h |
| shaders-real | EASU inline fix + bloom texel offsets done (b5fd8ce); waiting for its bench (pid 46803) to update tables | bench queued |
| shaders-slang | Slang/rust-gpu columns done (7c6c704); 10 real shaders' timings queued | bench queued |
| bench-langs, bench-parallel, bench-public | language/parallel/public tables; waiting for bench turns | bench queued |
| site | GitHub Pages: /docs (generated, search), /play (wasm interpreter, client-only), landing; enables Pages | ~4–5 h |
| release-extras | COMPATIBILITY.md, bench/reproduce.sh, tools/sign_macos.sh (dry-run only) | ~2–3 h |
| script-embedding | Lua replacement; hang fixed; full run in progress | push when it passes |
| shader-speed, js-interop, interfaces, compiler-scale, c-export, com-interop, ecs-concurrency, mutable-value-structs | done, in batch 3; some have bench follow-ups queued | — |

Each agent reports back; the coordinator relays stage reports to the owner.

## Machine

- Shared helpers in `~/Projects/fledge-wt/`: `job` (12 slots; `job --bench` runs alone), `RULES.md`,
  `AGENT-BRIEF.md`, `WIN-BRIEF.md` (rules for the win-every-table work), `QUEUE.md`.
- Job state: `/tmp/fledge-jobs` (`slot.N`, `bench/`, `bwait.*`, `lastbench`). Benches drain: once one has waited
  10 min since the last bench ended, new jobs stop starting until it runs (`JOB_DRAIN`, default 600 s). About one
  bench per 15–20 min; ~20 queued.
- Build targets: `/Volumes/KINGSTON/fledge-build/<worktree>/target` (symlinked). All new worktrees and builds go
  on KINGSTON. Free space: KINGSTON ~25 GB, internal ~32 GB. Remove the worktree and build dir of a branch once it
  is merged and pushed.
- Fuzz campaign: in `~/Projects/fledge-wt/hardening`, `bash tools/difffuzz/campaign.sh 20 target/camp9`
  (20 hours, output in target/camp9). It pauses while benches run. `br`/`ba` processes are its release and ASan
  builds; their huge "memory" in Activity Monitor is reserved address space (~390 GB, ASan ~20 TB), not use.
- Logs and scratch: `/private/tmp/claude-501/s/418310965371/scratchpad/<agent>/`.

## Plan and dates (MSK)

- Tonight: batch 3 into main; AIVERSE shaders; full Metal; memory-footprint merged; first table wins; benches
  overnight.
- 19 Dec ~11:30: fuzz campaign ends, triage.
- 20–21 Dec: memory rows (streaming, views, RSS floor), size rows (runtime trim), remaining speed rows.
- 21–22 Dec: all tables re-measured on a quiet machine, final LOSSES.md with "can't win" notes, release
  workflow, draft release, macOS sign + notarize, readiness report.
- **1.0 target: 22 Dec (±1 day).** Tag and publish only after the owner's written go-ahead.

## The owner's decisions (18 Dec)

- Everything goes into main after the full test run; release 1.0 after the full 24h fuzz; tag after fuzzing.
- 1.0 includes: AIVERSE blockers (C API, debugger, script embedding, ECS), Vulkan to a window, interfaces, value
  structs, memory, multithreaded benchmarks, Slang/rust-gpu in the shader comparison, iOS/Android/Web, D3D12,
  Metal; site + playground on GitHub Pages; compatibility policy; reproducible benchmarks; macOS signing only.
- 13:43 UTC: first place in every table, memory below C/Rust, size, full Metal, all AIVERSE shaders are 1.0, so the
  19 Dec release is off. Honest wins only; a tie within tolerance counts; rows that can't be won honestly get a
  note with numbers.
- Value structs: all 5 recommendations (`value struct`, copy on assignment, FDG0007/FDG2004, loop variable
  error, flat fields FDG0022). Interfaces: all 5 (explicit impl, closed set, f(x) calls, operator overloading,
  bounds).
- FMA: no flag in 1.0 (the owner, 19 Dec; this replaces the opt-in decision of 18 Dec). Rounding stays exact. The code
  stays on claude/fma.
- Privacy works through `internal/` folders, as in Go (the owner, 19 Dec): a leading `_` means nothing, since `_field`
  can cost 2 tokens where `field` costs 1; code under internal/ is visible only inside its module or package. Built in
  claude/merge-rev2. The compatibility promise covers public, documented names, never internal/.
- Loop regrouping (unroll-and-jam, exact rounding, a general pass) is in 1.0 (the owner, 19 Dec): claude/loop-blocking.
- PNG writing: adaptive compression, stronger for patterned images if it costs little time (the owner, 19 Dec).
- fs.write/fs.append naming. No memory caps or watchdogs.
- Deferred (the owner, 19 Dec): a stable C ABI (experimental in 1.0) and task cancellation to 1.1; the AIVERSE demo and
  the AI benchmark to 1.x. The losing table rows stay in 1.0. Estimate on 19 Dec, before this cut: 1.0 on 28-31 Dec.
- Deferred until after the release (the owner, 19 Dec): Rattle in a Linux VM under Rosetta, for tokens, lines and
  mistakes found, never times. Everything is ready: `bench/rattle/vm/vm.sh`; the downloaded files stay in
  /Volumes/KINGSTON/fledge-build/rattle (don't delete them).
- Planned for 1.1 (the owner, 19 Dec): a compiler written in Fledge. Nothing starts before 1.0; all agents stay on 1.0.
  Open: whether 1.1 needs all of it or the front end and the C backend first (decide after 1.0). Plan and figures (days are guesses, the rest is in experiments/selfhost/REPORT.md on claude/selfhost-probe,
  which also has a trial port of the lexer and the expression parser; don't merge that branch):
  - First a subset that compiles itself (6-9k Rust lines, 2-4 days, 2-3 agents), built so that it grows into the next step:
    lexer, parser and tree whole, "not supported yet" instead of shortcuts, output compared with the Rust compiler.
  - Then the front end and the C backend (24-31k lines, 6-12 days). JIT, VM and language server still need the Rust front
    end, so each language change is made twice until they move too. Everything: about 50k lines plus a JIT, 14-28 days.
  - Trial: same results as Rust on all 462 .fdg files; lexer 18 ms against 25 (busy machine). Release builds would hardly
    change; `check` could take 1.5-2.5 times as long unless the checker is designed to run on all cores.
  - In the way: no nested patterns or conditions in `match`, no `T?!E`, no struct map keys, `starts_with` without an offset,
    module tables not readable inside `parallel`.
  - For 1.0 stay the two faults it found: the panic on an unclosed `${` in a backtick string, and a loop round that is not
    freed when a helper fills a struct made in it (841 MB against 21).
- What is stable and what is experimental in 1.0 (the owner, 19 Dec) is one list, spec/stability.md; tests/stability.py keeps
  the marks of the pages the same. Threads are experimental until the complete check of shared data is in main. If it gets there
  before the freeze they become stable: set the row `concurrency` to stable, take out its row of what may change (with "the goal is") and the mark
  in spec/concurrency.md (the test names them), and "(*experimental*)" in README.md. Otherwise they become stable in 1.1.
- Deferred to 1.1: plugins / vtables (1.0 keeps interface layout opaque). AIVERSE porting: after 1.0.
- Deferred to 1.1 (the owner, 19 Dec): a mark that a C library may be used from several threads. In 1.0 a value that holds
  an object of a user's own C library stays in one task (otherwise a compile error, FDG0012); the others talk to that task
  through a channel. The mark must be able to come later without breaking programs.
- Deferred to 1.1 (19 Dec): invariants checked at every change of a struct: in locals, globals, structs, arrays and maps,
  and after name resolution. It needs a pass after type checking, with its cost measured. What 1.0 checks: spec/contracts.md.
- Deferred to 1.1 (19 Dec): in the JIT, no overflow check on a 2-D index `i*n+j` where n*n fits in an int and i and j are
  below n. Not built. The most it can give, measured with all overflow checks of the program off: matmul32 in `fledge run`
  about -50% cycles, a minimal program 2.12 to 1.07 Gcycles. Release builds and most other programs gain nothing. It removes
  a safety check, so it needs a fuzzer of its own (notes in QUEUE.md of 19 Dec).
- Deferred to 1.1 (the owner, 19 Dec): string interning, only where it pays, not for all texts of the language. To try:
  identifiers and module keys in the compiler, equal literals stored once, JSON keys and CSV headers while parsing.
  Measure each on its own after 1.0 (time and memory) and keep only those with a visible gain.
- Deferred to 1.1, with the AIVERSE move (the owner, 19 Dec): fixed-point numbers as types of a standard module, built on
  value structs and operators, not as a new primitive. Q16.16 and Q32.32; literals such as `1.5fx`, converted at compile time
  without going through a float; sqrt, sin and atan2 with the same result on every platform (lockstep, replays); mixing with
  floats without an explicit conversion is a compile error. Which operations: decide from what AIVERSE really needs.
- AIVERSE shaders (the owner, 19 Dec): texture tables in 1.0 as experimental; no pointers in GPU buffers and no Metal-only
  draw encoding. The five places that use them are listed with their rewrites in experiments/aiverse/README.md.
- Not doing: hand-written curve25519 for the Ed25519 row; third-party decoders without the owner's yes.

## Waiting on the owner

1. `xcrun notarytool store-credentials fledge-notary --apple-id <Apple ID> --team-id 2CGDESX4ZX` on this Mac
   (app-specific password; never in chat). Without it macOS binaries are signed but not notarized.
2. D3D12: whether WARP in CI is enough, or a Windows PC with a GPU is available; phones: whether emulators are enough.
3. The `objc.id` name (metal-full) and other experimental additions listed in agents' reports (`@export`,
   `link "x.js"`, `@c struct`, `--prefix`, `--asan`, freeze/atomics/ring/job graph).
4. The written go-ahead to tag v1.0.0 and publish, after the readiness report.

## Standing rules

- Into main only with `fledge-wt/land`; never force-push main. No PR unless asked.
- Destructive or irreversible steps, downloads, tagging and publishing need the owner's explicit yes.
- AIVERSE repo is read-only. Leave Bunker Wars (`/tmp/bw-*`, `~/Projects/bunker-wars`), npm/gradle/nuget caches,
  simulators and the owner's other processes alone.
- Tests run with `ANTHROPIC_BASE_URL` and `OPENAI_BASE_URL` unset; never call real LLM providers.
- Never git stash. No model identifiers in commits. Commit trailers:
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` and the Claude-Session line.
- Error codes: next free runtime code FDG1033; record new ones in QUEUE.md.

## Resuming

- To restart an agent: give it `AGENT-BRIEF.md`, `RULES.md` (and `WIN-BRIEF.md` for table work), its worktree and
  branch from the table above, and the last state from its branch log and QUEUE.md.
- A full test run: `job bash tests/run.sh` in a worktree (with the two env vars unset).
- A bench: `job --bench python3 bench/<table>/bench.py 5 --min`, then `bench/readme.py`, `bench/marks.py`,
  `bench/charts.py`, `bench/losses.py > bench/LOSSES.md`.
- Release: see RELEASE-1.0.md "Release itself" (release.yml builds the draft; macOS archives are re-signed and
  notarized on this Mac with tools/sign_macos.sh and uploaded with `gh release upload --clobber`).
