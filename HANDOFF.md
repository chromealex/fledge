# Fledge 1.0: handoff (28 Dec 2026)

The state of the 1.0 effort, for whoever picks it up: what is in main, what is left until the tag, what needs a decision,
the known limits, the owner's decisions, the rules, and how to resume. Older states of this file are in git
(the integration notes of 19 to 24 Dec: `git show 2367d019:HANDOFF.md`). Times are Moscow time (MSK).

- The plan: `release-1.0-rev2/` (RELEASE-1.0.md, ROADMAP-1.0.md, ACCEPTANCE.json). Where it contradicts this file, the
  owner's decisions here win. ACCEPTANCE.json quotes sentences of this file word for word: keep them when you edit.
- The steps of release day: RELEASE-1.0.md, "Release itself".
- **The tag stays on 3 to 5 January; what is not ready goes to 1.1** (the owner, 22 Dec: «Срок - давай сделаем что можем
  без сдвига, остальное в 1.1»). The release is a git tag only: nothing is signed, notarized or published, and users
  build from source with Rust and a C compiler.

## State on 28 Dec

- Main is afc3df45 (04:32). CI and the nightly run on it are green.
- No open issues. Two shader branches wait for a decision (below).
- The planned work for 1.0 is in main. What is left is checking, measuring and the release itself.

### In main since 25 Dec

- 25 Dec: the internal parts of the standard modules moved to `std/NAME/internal/`; the debugger and the fuzzers work with
  Xcode 27.3; names that Metal has taken (`level`, `mesh`, ...) work in shaders.
- 26 Dec: `fledge` asks the package index again after 429 or 5xx, then uses the kept copy; the packages bignum, glyphs, zstd,
  decimate and unwrap.
- 27 to 28 Dec: 39 pull requests of VirtualMaestro, landed through #47, #48, #50, #52 and #56: wrong results, compiler panics,
  modules, and memory of loops.
- 27 Dec: three tests repaired for Windows PCs with real GPUs (#49). The whole suite ran on such a PC (RTX 5080 and
  UHD 770, main 87030b35) and showed no fault in Fledge; libsodium, PostgreSQL, sanitizers and memory growth were not covered.
- 27 to 28 Dec, all eight open issues (#2 to #5, #13, #14, #17, #30):
  - #55: `http://` proxies without libcurl, and `no_proxy`. In a handler, SOCKS and `https://` proxies, and https on
    Windows, still hold the thread.
  - #56: functions with loops free what they replace in the data of their caller; five cases that passed silently are errors.
  - #57: `T!E` with a type parameter `E`; `[]`, `{}` and `none` as arguments take their type from the rest.
  - #58: the open points of the language and the modules. `json.write` writes U+FFFD for bytes that are not UTF-8.
  - #59: a loop frees its rounds when it calls a function that moves or stores an existing value (`src/splice.rs`).
- 28 Dec, #60: gaps of the release checklist in install, docs and the VS Code extension, which CI now runs in VS Code 1.82
  and the newest one.
- 28 Dec, #61 (VirtualMaestro): loops free the items that `filter` or a slice leaves out, and their rounds also when they
  call a function that has a freeing loop of its own. All test jobs of CI, with macOS and iOS, were green; about 13,000 random programs gave what
  the interpreter gives. The speed on the Mac is not measured yet: look at havlak, bench/big and the flagship.

CHANGELOG.md has the changes that users see.

## Left until the tag

| When | What |
|---|---|
| 28 Dec, end of day | The last risky changes (compiler, runtime, memory, object layout, maps). The owner reads spec/strings.md and spec/values.md: what they say cannot change in 1.x |
| 28 Dec, evening | Release rehearsal on all six targets: `gh workflow run release.yml --ref main -f draft=false`. It publishes nothing. The last green one was on 20 Dec (ae084d49) |
| 29 Dec, 00:55 | The Mac builds main; the full benchmark run starts at 01:00, tries again every 15 minutes until 04:30 if the Mac is busy, and ends at about 10:00 to 10:30. **Before 00:55 every other heavy job on the Mac has to stop** (the owner's computations, the AIVERSE CI runner). Nothing lands through the Mac until the run ends |
| 29 Dec | Full CI on all systems: `gh workflow run ci.yml --ref main -f systems=all`. Again the long runs on fresh main: tests/soak.py, and tests/threads.sh at 128 threads |
| 30 Dec, end of day | All other work in main, then the freeze: only repairs from here on |
| 31 Dec to 2 Jan | On the frozen commit: `bench/final.sh`, full CI, 24 hours of random tests, 4 hours of http and websocket, another rehearsal |
| 2 to 3 Jan | The evidence (`tools/release_evidence.py check`) and the readiness report; lost benchmark rows with their reasons |
| 3 to 5 Jan | The owner's written yes, the release commit, the tag v1.0.0 and its release run |

The benchmark run was put off three times (26, 27 and 28 Dec) because the Mac was busy, so the tables in main are still those
of 24 Dec and before: 308 of 1,248 rows lost, 940 won or tied (bench/LOSSES.md).

## Waiting for a decision

Two branches, new since the morning of 28 Dec. Both change the compiler.

- **`claude/shader-structs`**: shaders copy structs of other files, use their operators, and take `array(N, x)` of a value
  struct. It is contained in the next branch.
- **`claude/shader-gaps`** (about 4,600 lines): HLSL for Direct3D 11 and 9, `@slot`, shaders compiled at run time from C
  (`fledge_shader`), buffer addresses, draws encoded on the GPU, and a repair: `x >> n` of an int by a u32 lost the sign on the GPU.
  Its last commits say that the owner decides about main. On 28 Dec at noon macos-x86-64-std was red and two jobs were still running. Two
  commits are called "wip" and "tmp". The repair of the shift is a wrong result in main and can land without the rest.

## Known open points

- Windows ARM64: tests/data/postgres_transactions failed once in CI and the cause was not found. Main tries the
  connection again (ded7db5a), and CI has been green since.
- Linux arm64: the HTTP test server failed once; 322 runs on the Mac did not repeat it. Perhaps the port was taken.
- Intel Mac: the objc tests froze in about a third of the CI runs. Each part is a step of its own, which is a workaround.
- #56 made the test with loops in functions use 14 MB instead of 257, but 0.39 s of CPU instead of 0.22, and reading JSON keys
  0.040 s instead of 0.030 to 0.036. Look at both in the benchmark run.
- TechEmpower db and fortunes still lose.

Branches for 1.1, not for main before the tag: task-cancel (`cancel(t)` that ends waits; asking a task to stop is in 1.0),
opt-pointer, map-cache, geometry-solids, verify, ai-bench, demo-aiverse, selfhost-probe, lent-wip.
The branches of 21 to 24 Dec that the last handoff listed as not in main were checked on 25 Dec: they were older copies of
commits that main has.

## Known limits of 1.0

- Memory in frames that the system calls (iOS, MTKView): lists, maps and texts replaced there live until the program
  ends. The way around is to use them again and empty them with `pop`. In 1.1.
- What a loop does not free is in spec/memory.md, "Limits", and the cases that tests know in tests/growth_known.txt. The main ones:
  a cache in a struct field that a function fills and empties with `remove`; linked structures whose nodes move between
  parts (awfy Towers, about 0.5 KB a round); functions that recurse or return from inside a loop and store existing values.
  Loops under `--interpret` need not be flat.
- Large texts stored into older data stay until that data or the program ends (SPEC.md, "Limits of version 1.0"). Read a large
  file once, before the loop, or store only what you need from it.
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

## The owner's decisions of 25 to 28 Dec

- By 25 Dec: memory in frames that the system calls goes to 1.1, with the way around in the docs. This replaces the line of
  20 Dec below.
- 26 Dec: algorithms go into packages of the language; bignum, glyphs, zstd, decimate and unwrap are in 1.0.
- 27 Dec: finished work is merged into main without asking again («И вливай все в мейн без доп запросов»). The tag still
  needs a written yes.
- 27 Dec: all open issues go into 1.0 («Давай все в 1.0»). Done.
- 27 Dec: the benchmark run moved to 01:00 on 29 Dec. The published tables come from the Mac only; the Windows PC is for tests.

## The owner's decisions of 21 Dec

- Release = git tag only: no signed or notarized binaries and no publication; notarytool and changes to the live fledge-index are not needed.
- Benchmarks: since 22 Dec the tag no longer waits until every comparison is won or tied; lost rows go to 1.1 with a reason.
- WARP, software renderers and phone emulators are enough; no Windows PC with a GPU and no Intel Mac with its own GPU.
- The third step of memory (loops that call function values, replacing inside a called function) is in 1.0.
- Threads: left to us; they stay preview in 1.0 and become stable in 1.x after the sharing check and 128 threads.
- No own ChaCha20; encryption stays libsodium. C ABI 1 stays and is checked, but is experimental in 1.0 (22 Dec: a change gives a new number). The short forms of spec/short.md are in 1.0.
- @verify (Z3) goes to 1.1, on claude/verify.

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
Syntax (the owner, 28 Dec): `Vec(a, b, c)` makes a struct from its values in the order of its fields, and
`fn f(x: int) = x*x` needs no `-> int`; a body in `{ }` still does. The second needs a decision before the freeze: what
`fn f() = g()` means when `g` gives a value. The numbers and the risks are in release-1.0-rev2/ROADMAP-1.0.md, "Release boundaries", with the other work for 1.1.

## AIVERSE ports

- Methods of the engine, about 2,300 lines: the output is the same as that of the C++ originals on random input, in every
  mode. Nine mistakes by agents, none of which compiled and gave a wrong result; the second batch (about 875 lines) had no
  compile errors. The fix for two exported types of one name is in main.
- Shaders: 1,034 of 1,039 blocks use only features Fledge has, 5 are left out by decision. 64 are ported and valid, 25
  compared with the originals on Metal.
- The engine's repository is read-only. Its algorithm libraries, rewritten in Fledge, may go into this repository with the
  MIT author line (owner, 22 Dec): packages/. All other code of the engine stays out.

## Waiting on the owner

1. By the end of 28 Dec: read spec/strings.md and spec/values.md.
2. Before 00:55 on 29 Dec: a quiet Mac until about 10:30.
3. The shader branches: 1.0 or 1.1.
4. Before the freeze: is `fn f() = g()` an error in 1.0 when `g` gives a value (see "Plan for 1.1")?
5. The written go-ahead to tag v1.0.0, after the readiness report.

## Rules

- Two ways into main: on the Mac `~/Projects/fledge-wt/land`, elsewhere a pull request that is merged when its CI is green. Take
  the newest main into the branch first. Never force-push main.
- `[macos]` in the message of the last commit makes CI run the macOS jobs for a branch.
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
  For http and websocket: `FUZZ_SECONDS=14400 tests/fuzz.sh` (`FUZZ_JOBS=4` for more at once).
- Release: RELEASE-1.0.md, "Release itself". With the owner's yes, push the tag v1.0.0 and check its release run
  (`release_evidence.py check --tag v1.0.0`). Its draft job attaches the standings of the benchmarks
  (bench/losses.py); the draft is not published.
