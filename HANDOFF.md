# Fledge 1.0: handoff (25 Dec 2026)

The state of the 1.0 effort, for whoever picks it up: what is in main, what is open and when it lands, the known limits,
the owner's decisions, what waits on the owner, the rules, and how to resume. Older states of this file are in git.

- The plan: `release-1.0-rev2/` (RELEASE-1.0.md, ROADMAP-1.0.md, ACCEPTANCE.json). Where it contradicts this file, the
  owner's decisions here win.
- The work queue, with one line for each branch that waits: `~/Projects/fledge-wt/QUEUE.md` on the owner's Mac.
- **The tag stays on 3 to 5 January; what is not ready goes to 1.1** (the owner, 22 Dec: «Срок - давай сделаем что можем
  без сдвига, остальное в 1.1»). Winning or tying every benchmark row is no longer a condition of the tag; lost rows are
  reported with a reason (417 of 1,228 on 22 Dec). Risky changes (compiler, runtime, memory, object layout, maps) in main
  by the end of 28 Dec, all other work by the end of 30 Dec; then only repairs, the freeze, final benchmarks and CI on the
  frozen commit, 24 hours of random tests and 4 hours of http and websocket, the evidence and the readiness report, the
  owner's yes.
  The release is a git tag only: nothing is signed, notarized or published.

## State on 25 Dec

- Main is ded7db5a (24 Dec 21:12 MSK); CI on main green four times on 25 Dec. No landings from 24 Dec 21:12 to the
  afternoon of 25 Dec: the sessions stopped at the usage limit. Nothing was lost; no branch has commits newer than 24 Dec.
- The dates of 22 Dec hold: risky changes in main by the end of 28 Dec, everything else by the end of 30 Dec, tag on 3 to
  5 January.
- The full benchmark run (`bench/final.sh`) on ded7db5a started on 25 Dec on the quiet machine, with Ruby for arm64. Its
  tables are preliminary until the run on the frozen commit.

### In main from 22 to 24 Dec

- Memory: `delete x` by hand for structs, arrays and maps (FDG0035, FDG0036, FDG1035; 23 Dec). The compiler frees nodes of
  linked structures that have one owner (27a84be8 and before, 24 Dec; tests/movefuzz.sh). Db and Stream objects that a
  handler, task or part of parallel opens are closed when that work ends. Release memory of a 1M-line build 4.9 to 2.1 GB.
- HTTP: every request runs in a coroutine; waits in a handler (http.get, postgres, time.sleep) do not hold the thread;
  idle connections hold no buffers. TechEmpower server memory 36.5 MB against axum's 42.9.
- postgres in http handlers waits without the thread, also for server names (fd7b5eb0, owner: into 1.0); works on Windows.
- Parallel code: value structs stored by parts keep no memory; graph jobs that capture structs keep memory only when they
  store into them; spare chunks reused (binarytrees 5,875 to 472 MB).
- Maps keep key and value in the slot; short forms (spec/short.md); `fledge run --interpret` starts the light
  interpreter `fledge-interp`; `fledge profile -o x.trace.json`; `fledge add URL --path DIR`.
- std/fixed.fdg and packages/linear; libdeflate 1.27 for PNG and zip (owner's yes); image.encode_small on 3 threads.
- Extern functions return structs of numbers by value; Objective-C loops drain their pool every 64 rounds.
- Texture tables on D3D12 WARP and on Intel Macs (NAME_direct entries); rust-toolchain.toml pins Rust 1.99.1.
- Benchmark tables measured again in the quiet windows of 23 and 24 Dec (modules, objects, TechEmpower, scale).

### Who works on what

The work of 21 to 24 Dec was done by threads of the claude.ai project "Fledge", one per worktree in
`~/Projects/fledge-wt` and `/Volumes/KINGSTON/fledge-wt`: core, io, co-http, owner-track, par, object-layout, media, cabi,
arm64, ci, reliability, mem3-fn, delete, std, agentapi, packages, fixed-math, interp-lite, size, navigation. Each one's last
line in QUEUE.md is its next step. The coordinator wakes them or starts new threads from those lines.

## Scope change on 20 Dec

The owner moved all work planned for 1.1 into 1.0 except the compiler written in Fledge.
The [roadmap](release-1.0-rev2/ROADMAP-1.0.md) and ACCEPTANCE.json list the work by stage.
Every new item needs evidence before the tag. A planned feature can still be missing from the current preview.

- Since `17664c7d`, local checks have removed all 1,482 entries from `tests/growth_known.txt`.
  Recheck growth on the release commit.
- Finish memory in system callbacks. Check sharing before adding
  parallel row fills or marking C libraries safe for concurrent calls.
- Work on fixed-point numbers, invariants, cancellation, shader helpers and the tools in parallel.
- Agree on the C ABI, then check plugins with types unknown to the host. Exercise Windows ARM64 before freezing the ABI.
- Measure interning and the JIT index proof separately. Keep the overflow check whenever the proof fails.
- Include the public package index, the expanded agent API and Windows ARM64 from the roadmap's release boundaries.
  The owner approved slug and four standalone modules at 0.1.0. Further live index changes need separate approval. The AI benchmark and the large AIVERSE demo stay in 1.x.

## Now: everything goes into main

The owner, 19 Dec 23:19 MSK: merge everything into main. Finished and tested branches land tonight and in the morning;
tonight's measurements are put off until 20 Dec 09:00. Nothing lands that is known to give wrong results or to be worse
than main, and main keeps building.

## Integration on 20 Dec

- Batches 4 and 5, the oldest Linux checks and the late HTTP reader are together. This includes the stream APIs,
  hot reload, the profiler, the stability pages, CI logs and the steady clock.
- Keep stream cleanup on early returns even in functions without threads. The memory checks now cover the new stream
  calls. Four CSV and SQLite cases stopped growing in all three modes.
- The image fuzzer runs with all its undefined behaviour checks. The HTTP upload test lets the OS pick the port.
- The callback fix covers unused Objective-C arguments and address checks through helpers. The frame memory limit below
  still applies. Shader tests cover nested buffer arguments and check the output against the CPU on Metal.
- Benchmark rankings compare the same metric and mode, count ties and show gaps within 3% separately.
- [Manual CI](https://github.com/chromealex/fledge/actions/runs/50603774110) and the
  [archive trial](https://github.com/chromealex/fledge/actions/runs/50607980467) passed on ae084d49.
  All six targets built and installed. Repeat on the frozen commit. A trial does not tag or publish.
- Read-only globals are in main. See spec/globals.md and tests/export/{tables,badinit,reenter,retry}.
- Generated C headers check layout in the host. The independent clients and the nested mutable struct
  passed on macOS ARM64 and x86-64 under Rosetta. Check native CI on both architectures before the ABI freeze.
- PostgreSQL pools are released on close and failed open. Keep transactions on a single thread.
- Integer modes are experimental. Run tests/modes.sh, tests/hot.sh, tests/export.sh and tests/shaders.sh together.
  A Fledge function named checked or unchecked must be renamed. Use @export(checked) to keep an existing C symbol.
- `array(2, [0])` now builds independent rows. For a shared row use `map(range(0, 2), i => row)`.
  In both interpreters an integer grid can be replaced in a loop with a scalar update. See spec/memory.md.
- Locked fetch works on a read-only project with vendored dependencies and an empty cache.
- The memory tests have no known growth entries for run or release. Replacing a field of a fresh local in a
  counted loop removed 40 interpreter entries. A direct setter on the same kind of local removed 40 more.
  Both interpreters now reclaim discarded pushes on private stacks, removing another 40 entries.
  Independent assignments to globals removed 40 more, including a generated JSON reader in fixed code.
  A periodic store to a private array removed 40 more. The last full period of values stays live.
  Writes to a field or cell of a fresh element removed another 80.
  Bounded private queues and periodic writes to private maps removed the last 80.
  Both interpreters passed all 838 cases on the local memory branch.
  On the integrated build, VM zip.read and zip.read_max exceeded the short-run threshold
  within the test margin. Both were below it on repeat and through 64,000 calls.
  The growth suite now covers 840 cases. The private callback field in frame_value stays flat.
  A leading text update in frame_replace also stays flat in all five modes through 320,000 rounds.
  In the combined run sqlite.close in VM and sqlite.open, process.run and process.pipe in Tree
  crossed the short-run threshold within the test margin. Both interpreters stayed below it
  through 64,000 SQLite calls and 6,400 process calls in the longer checks.
  Isolated calls with private callbacks stay flat through 40,000 rounds in both interpreters.
  This includes calls with scalar or text inputs and standard math functions. The scores in
  tests/rounds/isolated_text.fdg survive while temporary arrays are freed. Keep the guards for fixed
  code, global state, threads and other foreign functions.
  Check system callbacks separately.
  The growth test does not replace a long-running server test.
- Embedded reload can discard superseded code and its constants between calls. See spec/hot.md for limits.
  Check suspended coroutines across two programs in tests/hot.sh before changing this rule.
- The channel charts compare both Fledge builds with Go, Rust, C and C++ on elapsed time, CPU and p99.
  Repeat on a quiet machine before the freeze.

## In main since the morning of 19 Dec

`/tmp/fledge-land/log` on the Mac lists every landing (78 on this day). The main ones:

- Merge batch 3 (21 branches) and rev2, the owner's second line of work; `internal/` folders; `for r in q` streaming loops.
- Compile errors: a package that uses a capability it does not declare (FDG0028), changeable data shared with another
  thread (FDG0012), an index that is always out of range (FDG0030). Values with C pointers stay on their thread.
- Texts: two repairs for texts that were lost in loops (small files, `+=`), and repairs for faults that random tests found.
- `parallel for`, first step: what a part stores through its own item stays (6c2629e3). It is not the complete rule.
- AIVERSE shaders and texture tables (experimental); Metal tests on Intel and Apple Macs; bindings from windows-bindgen.
- Windows: zip works, file names in any letters, paths over 260 characters.
- Builds with GCC 11, clang 14 and glibc 2.34; clear time limits and SKIP lines in tests; CI in parts.
- The website with docs, playground and all benchmark tables: https://chromealex.github.io/fledge/
- Memory, steps 1 and 2: new values that calls give back, functions that store into the data of their parameters.
- Memory, step 3: a function that a keep loop calls frees what it replaces in the caller's data, also a struct or array
  from its own variable; a call of a function value whose functions all make what they give back gives new data
  (tests/ok/keep_callee.fdg, tests/ok/keep_fn_value.fdg, tests/memory/callee.fdg and fn_value.fdg: 0.1 to 1 GB before,
  1 MB now). What stays (spec/memory.md, Limits): function values that C gives or that give back data they got, and a
  variable stored more than once or declared inside an `if` or a loop.

## Open for 1.0

| What | Owner | When |
|---|---|---|
| Full benchmark run on a quiet machine; README charts and the bench page (preliminary) | this handoff | 25 to 26 Dec |
| Windows ARM64 CI: one failure of tests/data/postgres_transactions, cause unknown | co-http | 28 Dec |
| TechEmpower db and fortunes rows still lose | io | 30 Dec |
| Win or tie lost rows; a reason for each gap (`bench/losses.py`) | each thread for its tables | 28 Dec (risky), 30 Dec |
| Intel Mac: the objc tests freeze in about a third of CI runs (each part is its own step, a workaround) | ci | before the freeze |
| Branches with commits not in main by content: rel-d3d12-tables (6, logged as landed: check), media-tables2 (2), night-bench, object-layout2, simd-box, co-http, rel-agentapi (1 each) | their threads | 28 Dec |
| Soak (tests/soak.py) and tests/threads.sh at 128 threads on fresh main | reliability | 29 Dec |
| Full manual CI on main (`gh workflow run ci.yml --ref main -f systems=all`) | ci | 29 Dec, and on the release commit |
| `std` into internal/, the freeze, bench/final.sh on the frozen commit, 24 h + 4 h random tests, evidence, readiness report | coordinator | 30 Dec to 2 Jan |
| The owner's written yes, then the tag v1.0.0 | owner | 3 to 5 Jan |

On branches for 1.1, not for main before the tag: task-cancel, opt-pointer, map-cache, geometry-solids, verify, ai-bench,
demo-aiverse, io-pgdns (its 1.0 part landed as io-pgdns-r2), selfhost-probe.

## Current preview limits

- Memory in frames that the system calls (iOS, MTKView): lists, maps and texts replaced there live until the program
  ends. The way around is `pop`. Fix before the 1.0 freeze.
- A loop that stores a value in a second place and replaces it later may grow. Loops under `--interpret` need not be flat;
  one known case for 1.1: a map in a struct field that a function fills and empties with `remove` (a cache with eviction)
  keeps the arrays, maps and structs stored there in every mode; texts stay flat except under `--interpret` (spec/memory.md).
  A second case: a loop that rebuilds a linked structure in older data and moves nodes between its parts (awfy Towers,
  about 0.5 KB a round) keeps the old nodes until the loop ends (spec/memory.md).
- An object of a user's own C library stays in one task (FDG0012); other tasks talk to it through a channel.
- Parallel loops can update an item's fields through helpers. The compiler checks aliases and rejects changes to
  shared data. Duplicate items in a loop that updates them give FDG1034. See spec/concurrency.md for limits.
- Release builds of chains with thousands of links take seconds. The playground will allow 85 `else if`, 50 links in other
  chains and 50 levels of nesting.
- Shader helpers take storage, workgroup and uniform arrays by name. They cannot return buffers or take local arrays,
  texture tables or mesh outputs. GPU buffers cannot contain pointers. Metal-only draw encoding is still missing.
- No binary is signed or notarized: 1.0 is a git tag (owner, 21 Dec).

## Stable and experimental

`spec/stability.md` is the list (the owner agreed on 19 Dec; the page came with batch 5). On 22 Dec the owner narrowed it:
only the core of the language is stable (SPEC.md, errors, functions, short, streams, strings, numbers, generics, values,
globals, compatibility); the tools, all standard modules, licenses and the C ABI are experimental in 1.0. Threads (`parallel`,
`spawn`, channels, `mutex`, `atomic`) stay preview (experimental) in 1.0, decided 21 Dec; stable in 1.x after the
complete sharing check and the runs on 1 to 128 threads. Experimental: `freeze`, rings, atomic arrays, job graphs, value structs, interfaces,
contracts, the C interface, packages and permissions, conditional code, shaders, `checked`/`unchecked`, and the modules
marked so in the list. The exported C ABI keeps its number check; a change gives a new number.
`tests/stability.py` keeps the marks of the pages the same. When threads become stable: set the row `concurrency` to stable,
take out its row of what may change, the mark in spec/concurrency.md and "(*experimental*)" in README.md.

## The owner's decisions of 19 Dec

- AIVERSE shaders: for 1.0 a random sample of 60 ports is the proof, about ten of them compared with the originals.
- `array(n, x)`: what is written new inside is made for each place; a name inside stays shared; a bare `array(2, row)` is a
  compile error that shows both ways.
- `checked`/`unchecked`: all of it in 1.0. Memory in frames that the system calls moved into 1.0 on 20 Dec.
- The goal for agents: no mistakes at all.
- Before 1.0, beat or tie the best rival in as many benchmark comparisons as possible (a goal since 22 Dec, not a condition of
  the tag). `python3 bench/losses.py --require-first --allow-ties` checks it.
  A difference of at most 3% of the larger magnitude counts as a tie. Report the reason for every remaining gap.
  Use the main mode of each table, the baseline of each chart and both builds for channels.
  The same tolerance applies to memory against C and Rust and to token counts against every rival.
- README has only the two summary charts (compiled, interpreted) with CPU, GPU, memory, tokens and compile time;
  everything else is on the bench page.
- The four ideas taken from Rattle are in 1.0. Rattle itself in a Linux VM: after the release (`bench/rattle/vm/vm.sh`;
  keep /Volumes/KINGSTON/fledge-build/rattle).
- Compile errors for undeclared capabilities, shared changeable data and indexes always out of range; a warning for loops
  that read past the end.
- `@fma` is not in 1.0; rounding stays exact. Loop regrouping for matrix products is in 1.0.
- Privacy works through `internal/` folders as in Go; a leading `_` means nothing.
- PNG writing: adaptive compression. The AIVERSE demo and the AI benchmark: 1.x.
- The live registry (fledge-index) changes only with a new yes of the owner.
- From 18 Dec and still valid: value structs and interfaces as recommended, `fs.write`/`fs.append`, no memory caps or
  watchdogs, tag only after the random tests, AIVERSE moves to Fledge after 1.0.

## The owner's decisions of 21 Dec

- Release = git tag only: no signed or notarized binaries and no publication; notarytool and changes to the live fledge-index are not needed.
- Benchmarks: since 22 Dec the tag no longer waits until every comparison is won or tied; lost rows go to 1.1 with a reason.
- WARP, software renderers and phone emulators are enough; no Windows PC with a GPU and no Intel Mac with its own GPU.
- The third step of memory (loops that call function values, replacing inside a called function) is in 1.0.
- Threads: left to us; they stay preview in 1.0 and become stable in 1.x after the sharing check and 128 threads.
- No own ChaCha20; encryption stays libsodium. C ABI 1 stays and is checked, but is experimental in 1.0 (22 Dec: a change gives a new number). The short forms of spec/short.md are in 1.0.
- @verify (Z3) goes to 1.1, on claude/verify.

## Plan for 1.1

The compiler written in Fledge stays in 1.1. Start after 1.0. First build a subset that compiles itself,
then the front end and C backend. The estimates of 2 to 4 and 6 to 12 days are guesses.
The trial on `claude/selfhost-probe` stays separate. Do not merge it into 1.0.
Memory, first (26 Dec): free texts of more than 64 KB before the program ends. In 1.0 they stay until exit, so a loop
that re-reads a large file each round and stores structs into a map made before it grew to 150 GB in a test. 1.0 documents it
with the workaround (SPEC.md, Limits of version 1.0).
Next for memory (22 Dec): free a replaced structure that only its own parts reach. It covers two cases that grow in 1.0:
a function that stores into a map of a struct field and `remove`s from it (a cache with eviction: non-text values in every
mode, texts under `--interpret`), and a loop that rebuilds a linked structure in older data and moves its nodes between
parts (awfy Towers). Ways: ownership of a linked structure in own.rs, or a collector for the rounds of a loop.

## AIVERSE ports

- Methods of the engine, about 2,300 lines: the output is the same as that of the C++ originals on random input, in every
  mode. Nine mistakes by agents, none of which compiled and gave a wrong result; the second batch (about 875 lines) had no
  compile errors. The fix for two exported types of one name is in main.
- Shaders: 1,034 of 1,039 blocks use only features Fledge has, 5 are left out by decision. 64 are ported and valid, 25
  compared with the originals on Metal.
- The engine's repository is read-only. Its algorithm libraries, rewritten in Fledge, may go into this repository with the
  MIT author line (owner, 22 Dec): packages/. All other code of the engine stays out.

## Waiting on the owner

1. The written go-ahead to tag v1.0.0, after the readiness report.

## Rules

- Into main only with `~/Projects/fledge-wt/land`; never force-push main. No PR unless asked.
- Destructive or irreversible steps, downloads, tagging and publishing need the owner's explicit yes.
- The repository is public: details of security faults stay out of commits, tests and messages until the repair is in main.
- Builds and worktrees go to /Volumes/KINGSTON. Leave Bunker Wars, the caches of npm, gradle and nuget, the simulators and
  the owner's other programs alone.
- Tests run with `ANTHROPIC_BASE_URL` and `OPENAI_BASE_URL` unset; never call a real LLM provider.
- Never git stash. No model identifiers in commits. Corpora kept back for testing stay closed to tuning.
- Signing: never export the key or print secrets; nothing is signed or sent to Apple for 1.0 (tag only).

## Resuming

- `RULES.md` and `AGENT-BRIEF.md` in `~/Projects/fledge-wt/` are for every agent, `WIN-BRIEF.md` for work on the tables.
  Worktrees: `git worktree list`; the state of a branch is in its log and in QUEUE.md.
- `land` puts a branch into main: merge, build, fast tests, push. `land-order` there is the order of the queue.
- `job CMD` runs something heavy in a slot, `job --bench CMD` a measurement alone. All tests: `job bash tests/run.sh`.
- Final benchmarks: `bench/final.sh`, 8 to 9 hours, from a commit with the steady clock, 20 GB free on KINGSTON.
- Final random tests: `python3 tools/difffuzz/final.py prepare --commit HASH`, then
  `caffeinate -is python3 tools/difffuzz/final.py run`.
- Release: RELEASE-1.0.md, "Release itself". With the owner's yes, push the tag v1.0.0 and check its release run
  (`release_evidence.py check --tag v1.0.0`). Its draft job attaches the standings of the benchmarks
  (bench/losses.py); the draft is not published.
