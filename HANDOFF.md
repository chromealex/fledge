# Fledge 1.0: handoff (2 Jan 2027)

The state of the 1.0 effort, for whoever picks it up: what is in main, what is left until the tag, what needs a decision,
the known limits, the owner's decisions, the rules, and how to resume. Older states of this file are in git
(the integration notes of 19 to 24 Dec: `git show 2367d019:HANDOFF.md`). Times are Moscow time (MSK).

- The plan: `release-1.0-rev2/` (RELEASE-1.0.md, ROADMAP-1.0.md, ACCEPTANCE.json). Where it contradicts this file, the
  owner's decisions here win. ACCEPTANCE.json quotes sentences of this file word for word: keep them when you edit.
- The steps of release day: RELEASE-1.0.md, "Release itself".
- **The tag stays on 3 to 5 January; what is not ready goes to 1.1** (the owner, 22 Dec: «Срок - давай сделаем что можем
  без сдвига, остальное в 1.1»). The release is a git tag only: nothing is signed, notarized or published, and users
  build from source with Rust and a C compiler.

## Start here

Everything needed to go on is in this repository; no chat has to be read. "The owner" is the owner of this repository. They
decide about the language, dates, tag and publishing. Write to them in Russian, short, and ask one question at a time.

1. Read AGENTS.md (where things are, how to build and test), then this file, then RELEASE-1.0.md, "Release itself".
2. Look at what moved since this text: `git log origin/main`, the open pull requests, and the CI runs of main. The agents before
   you stopped on 28 Dec at the owner's word; all of the work below is yours now, with the two open pull requests.
3. Go through "In flight" below, then the table "Left until the tag".

Where the work is done:

- **Any machine, and CI**: work on a `claude/TOPIC` branch, open a pull request, merge it when its CI is green. This is enough for
  code, tests, documents and the release rehearsal.
- **The owner's Mac** (M3 Ultra, 28 cores; the repository is in `~/Projects/fledge`): only it gives the benchmark tables that are published
  and the 24 hours of random tests. Before any work there read `~/Projects/fledge-wt/RULES.md`; "Resuming" below has the commands.
- **A Windows PC with real GPUs** was used once for tests. Ask the owner before using it.

## State on 30 Dec

- All of the planned work for 1.0 is in main. What is left is checking, measuring and the release itself.
- 29 and 30 Dec: the owner wants as much as possible in 1.0 («Давай максимально все в 1.0») and the tag still on 3 to 5 January. So
  #133 and #175 brought more than fifty pull requests into main, each with its own commits, after full CI, all tests on the Mac and random
  programs on both. They are merge commits: if the random tests after the freeze find a fault in one of them, revert that part alone.
- For 1.1 (the owner, 30 Dec): #151, vector types found by a second round of checking. #149, the package box3d, was meant for 1.1 too, but
  was merged on 30 Dec before the freeze and stays. With #151 wait #160
  (arrays on the stack), #177 (long texts in loops), #180 (memory of box3d), #182 (a parallel `map`) and #185 (replacing
  many maps takes time with the square of their number), which change what is freed, when, or how it is found.
- Issues 72, 90, 97, 111, 119, 127, 147 and 169 are limits or small wishes for 1.1; the docs name the limits.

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
- 28 Dec, d906292b to dc5548c7: the shader work. Repairs: `x >> n` lost the sign on the GPU, NaN in SPIR-V, structs of other
  files. New and experimental: HLSL for Direct3D 11 and 9, `@slot`, shaders compiled at run time from C (`fledge_shader`),
  buffer addresses, draws encoded on the GPU.
- 28 Dec, #68: `fn f() = g()` without a result type is an error when `g` gives a value (FDG0008), so that 1.1 can infer the type.
  The check is `lost_value` in src/check.rs, its cases are in tests/short.sh. With it: one test may take 1800 s on Intel Macs in CI.
- 28 Dec, #69 (VirtualMaestro): `zip.extract` into "" wrote to the root of the disk; limits in reflect, image and terminal.
- 28 Dec, #70 and #71 (VirtualMaestro; the owner: «Бери в 1.0»): a loop may store a choice between literals, and a loop that cannot free
  its rounds frees what its other statements make (`free_parts` in src/regions.rs). Checked together with main: full CI, all tests on
  the Mac, and about 2,300 random programs under ASan, 1,800 of them made for these two. Look at their speed in the benchmark run.

CHANGELOG.md has the changes that users see.

## Left until the tag

| When | What |
|---|---|
| 30 Dec, end of day | All other work in main, then the freeze: only repairs from here on. Since 31 Dec only a wrong answer or damaged memory in a correct program, seen by whoever repairs it, goes in. The owner has read spec/strings.md and spec/values.md (28 Dec, no remarks): what they say cannot change in 1.x |
| 31 Dec to 2 Jan | On the frozen commit: `bench/final.sh`, full CI, 24 hours of random tests, 4 hours of http and websocket, another rehearsal, tests/soak.py, tests/threads.sh at 128 threads |
| 2 to 3 Jan | The evidence (`tools/release_evidence.py check`) and the readiness report; lost benchmark rows with their reasons |
| 3 to 5 Jan | The owner's written yes, the release commit, the tag v1.0.0 and its release run |

The benchmark run of 1.0 took place on the Windows PC on 1 Jan, on 9fcc9b9d ([bench/windows](bench/windows/README.md)). The tables of the Mac are
still those of 24 Dec and before. In both together 559 of 1,728 rows are lost (bench/LOSSES.md); on Windows alone 251 of 480.

What the measurement closes in ACCEPTANCE.json (the other outputs are in bench/windows/raw/extra):

| item | state on 1 Jan |
|---|---|
| 14.2 start, p99, allocator, scaling | measured on Windows; the allocator on 1 to 28 threads |
| 15.4 interning | measured: repeated names and literals gain time and memory; those that are all different lose time; json stays the same; csv headers lose time |
| 17.4 language server | measured, 100,000 and 1,000,000 lines |
| 14.5 index proofs of the JIT | the speed is measured: no gain over ten programs (without the proofs 0.4% faster, within the noise); the differential part are the random programs of the 24 hours |
| 24.2 benchmarks on the release commit | measured on Windows, not on the Mac; lost rows are in LOSSES.md, not each has its own reason |
| 14.1, 15.1, 16.1 speed, memory and size tables | in part: without shaders, the modules crypto, http, jobs, llm, mail, postgres, process, sqlite, websocket and zip, and the suites clbg and hanabi |
| 17.1 100,000 and 1,000,000 lines | **open on Windows**: `check` and `build` work at both sizes; `build --release` fails at both, `run` of 1,000,000 lines in half of the runs |
| 11.3 calls of Objective-C, 14.3 energy and shader compile time | **open**: only possible on a Mac |

## In flight on 2 Jan

- **The commit to check is f53be7f1.** On 2 Jan more came into main after the freeze of 1 Jan (9fcc9b9d): two repairs of shaders (2cac177e) and constant
  tables, `const DISK = [vec2(0.0, 1.0), vec2(0.5, 0.25)]` (EXPERIMENTAL; it also changes src/check/global.rs). The checks made on 9fcc9b9d have to
  run again: full CI, the rehearsal, the random programs, http and websocket.
  The tables of 1 Jan (bench/windows) were measured on 9fcc9b9d. For all 101 programs of bench/ with a `main` and 238 of tests/ok, the compilers
  of both commits write the same C (`build --release --emit-c`, Linux x64), and src/clif.rs, src/cgen.rs, the VM and the runtime did not change.
- claude/release-1.0 comes into main without the lines of README.md that name the tag. They belong to the release commit
  (RELEASE-1.0.md, "The release commit"), as each push to main deploys the website.
- Then: full CI by hand on main, the evidence, the readiness report, and the owner's written yes.

## In flight on 30 Dec, evening

- **CI on main**: full CI by hand (`gh workflow run ci.yml --ref main -f systems=all`) was green on eb87036a on 28 Dec (run 52268588653). Start
  it again on the frozen commit.
- **Release rehearsal** on all six targets: green on 3694ea13 on 28 Dec (run 52368759580). Start it again on the frozen commit. It passed
  when build, test and install are green for the six systems, and install with glibc 2.34 (the list is `job_lists.release` in
  ACCEPTANCE.json); the jobs draft and install-from-release must be skipped.
- **Before the release commit**: read the section 1.0 of CHANGELOG.md again after the last merges. What each box of the checklist
  still needs is in RELEASE-1.0.md, "What the boxes wait for" (state of 27 Dec). `DOWNLOADS` in tools/site.py stays False, as 1.0
  is only a tag.
- **The benchmark run**: two nights gave only parts. On 29 Dec it ended after 69 of 115 steps (8f97fd65; a fault of the script, repaired
  in #117), on 30 Dec other programs of the Mac took cores (400b6e0e; 10 clean steps of 52,
  `/Volumes/KINGSTON/fledge-build/night-1230-repeat.md`). The run on the frozen commit replaces both. Agree its night with the owner.

## The benchmark run

The published tables were measured before 25 Dec with clang 17.0.0 and node 22.23. A full run with Xcode 27.3 (clang 21.0.0) has
never finished; never mix the two in one table or chart. Use nothing from the folders `final-3a66fcb9`, `final-ded7db5a`,
`final-rehearsal-1225`, `final-fixes-26` and `final-tuning` on KINGSTON: they are broken off, or only rehearsals. A run before
the freeze is preliminary, as the final one is on the frozen commit; it shows whether #56, #59 and #61 cost speed.

Before it:

- The Mac has to be quiet for about 9 hours. The owner's computations and the AIVERSE CI runner have to be stopped. Stop them
  only if the owner says so for that night; the runner only when it has no job.
- Hold landings: write a reason into `/tmp/fledge-land/HOLD`, and remove the file after the run. Merge no pull request either.
- Xcode 27.3 with the Metal toolchain (`xcrun metal --version`), and 20 GB free on KINGSTON. All output and temporary files go there.
- Unset `ANTHROPIC_BASE_URL` and `OPENAI_BASE_URL`. Start it from `/bin/bash`, not in the background of zsh, which gives nice +5.

How to run it:

1. The worktree is `/Volumes/KINGSTON/fledge-wt/quiet-bench`. It keeps sources of rivals that git ignores (bench/public and others); a copy
   for a new worktree is in `/Volumes/KINGSTON/fledge-build/bench-public-upstream`. Check out the commit there and run
   `cargo build --release -j 12`.
2. `export TMPDIR=/Volumes/KINGSTON/fledge-build/tmp-final`, then
   `bench/final.sh COMMIT --out /Volumes/KINGSTON/fledge-build/final-COMMIT`. It has 115 steps; `--list` prints them.
3. Exit code 5 means that the Mac is not quiet, and 1 that some steps failed. In both cases run it again with the same `--out`:
   finished steps are left out. The other codes are in the head of the script.
4. `/Volumes/KINGSTON/fledge-build/night-1230.sh` does all of this at night: it waits until the CI runners have no job, stops them,
   measures and starts them again. Put /opt/homebrew/bin first in PATH, else an x86-64 Ruby stops some steps. Copy it, change the dates and the file names in it, start it detached with nohup, and keep
   the Mac awake with `caffeinate -ims`. `pmset -g assertions` shows that.

After it: the script merges the tables, charts and bench/LOSSES.md into the worktree and commits nothing. Look at the failed steps,
set `COMPILERS` in bench/reproduce.py to clang 21.0.0 and node 26.14 in the commit of the tables, mark the figures as preliminary until
the run on the frozen commit, update this file, and land it. Lost rows do not hold the tag; they stay in bench/LOSSES.md.

## Known open points

- Windows ARM64: tests/data/postgres_transactions failed once in CI and the cause was not found. Main tries the
  connection again (ded7db5a), and CI has been green since.
- Linux arm64: the HTTP test server failed once; 322 runs on the Mac did not repeat it. Perhaps the port was taken.
- Intel Mac: the objc tests froze in about a third of the CI runs. Each part is a step of its own, which is a workaround.
- #56 made the test with loops in functions use 14 MB instead of 257, but 0.39 s of CPU instead of 0.22, and reading JSON keys
  0.040 s instead of 0.030 to 0.036. Look at both in the benchmark run.
- Intel Macs in CI are slow: tests/memory.sh took 599 and 860 s of its limit of 900 s on main on 28 Dec, and went over it on a
  branch (1081 s). Since #68 the limit is 1800 s there.
- Features in Cargo.toml change the names in the linker order files and make macos-arm64 red. After such a change, or a new
  version number, run tools/order.sh and tools/order_interp.sh again on a Mac.
- The linker order files name the functions of `cargo build --release` only. A binary of the profile dist (the archives of release.yml)
  is linked without them on Apple silicon, so hello world should need about 6 MB there instead of 3.7. It does not touch 1.0, which users
  build from source.
- TechEmpower db and fortunes still lose.
- Windows x64: MinGW gcc has no native thread variables, so each read of those of src/runtime.c (`tn_ks`, `tn_stack_lo`, TN_TLS) goes
  through `__emutls_get_address`. A trial on 30 Dec (i9-14900K, 59161f1c, not a quiet machine): brainfuck of kostya 27 s, 3 s from the
  same C with clang. For 1.1: either clang for MinGW in `CCS` (src/lib.rs), where the runtime, the C of the modules and the program
  must all come from the same kind of compiler, as the two keep thread variables in different places; or the block of thread
  variables that macOS has (TN_TLB) for Windows. Both change the runtime, so neither went in on the day of the freeze.
- Windows x64, found on the frozen commit: `math.tan(-96.85841)` ends in another digit in release, as gcc computes the constant and the C
  library of Windows gives another last bit; spec/modules/math.md allows that between systems, but not between modes. For 1.1: no
  constant folding of these functions, or say it in the spec. And `link "z"` looks for z.dll, libz-1.dll and z1.dll, not zlib1.dll (src/native.rs).
- The same on Linux with clang: `sin` and `cos` of a constant f32 (vector.quat_axis_angle(..., 1e10)) end in another digit in release. With
  -fno-builtin the difference is gone; the gcc of ubuntu-latest does not have it.
- 30 Dec, repaired before the second freeze (3eb024db, #191, #192, #194): gcc 15 and 16 lose an argument in the pass ipa-bit-cp and
  the heap was damaged; loops freed the text keys of a replaced map that `keys(m)` still held; `v.yx = v` gave wrong lanes in release
  and in the interpreter; two compiler crashes on wrong GPU programs.
- 31 Dec, repaired after the second freeze (#205, #214). This freeze was 6a4d8c4d; its code is that of ad2df51b, on which the checks ran:
  - Wrong results or freed memory in correct programs: a loop inside a loop freed a text that a variable of the outer one still held;
    an item that a loop stores back into its array (#207); after any `delete`, two maps could share one table (#212); `spawn` of a
    built-in such as `send` is an error now (FDG0012); `0.0-float(n)` gave -0.0 for n = 0 with gcc 12 to 15 in release.
  - Shaders: #195, #196, #197 (up to 6988d8d7) and #198; and the panic of src/check/iface.rs:309 is gone.
  - Random programs that hold replaced values, or put items back into arrays, found the first ones: 118 of 5,000 and 1,162 of 4,000 were
    wrong before, none of 20,000 and 60,000 after, on Linux and macOS.
- 1 Jan, repaired after the third freeze (#218). The freeze is now 9fcc9b9d:
  - Shaders, numbers from 2^31 on next to an int (#215, all that was left of #197): a hash such as `h = x*0x9E3779B9; h ^= h>>15` gave
    another value on the CPU than on the GPU. `vec2(9000000000, 1.0)` is refused now (FDG0006).
  - Metal: numbers that no u32 holds were not cut to 32 bits, a `long` that overflowed lost its sign in a later shift (undefined in MSL,
    so + - * << of a long are done with a ulong there), and -2147483648 was a number of 64 bits.
  - While one thread ran the first `freeze` of a program, a large map or array that another thread grew could be taken for a frozen one:
    a false FDG1029. ThreadSanitizer found it; seen only with a pause of 100 ms put into tn_fz_reserve.
  - 27,000 random expressions with int, u32, long and large numbers agree between CPU and Vulkan (lavapipe), the same ones between CPU
    and Metal. One does not compile on the Metal of the macOS runner ("Compilation failed"), and does on macOS 27.3.1. `clamp` of
    constants with low above high is refused for WGSL, SPIR-V and HLSL, but not for Metal.
- tests/shaders/gpu.py takes a runner for Vulkan only if its name starts with `vkrun`, and ends with 0 when the runner skips a shader:
  who counts results must look for "agree".
- Left for 1.1: #199 to #204, #206, #208 to #211, #213 and #217 (loops that free more, they only save memory) and #216 (a test on fast Windows).
- 31 Dec, random programs on 6a4d8c4d (CI run 52981517513, Linux): about 59 core-hours of programs in all modes, 15 of races, 4 hours of
  http and websocket. New were only the race of the first `freeze` and a panic of `fledge check` on a wrong program (src/check/iface.rs:317, for 1.1).
- 1 Jan, random programs on 9fcc9b9d (CI run 53091031395, Linux): 48 core-hours of programs in all modes, 15 of races, more than 4 hours of http and
  websocket. The four jobs of programs are red with 125 findings, all looked at by 2 Jan; none is a wrong result of the compiler:
  - 105: UBSan's "incorrect function type" at http and websocket handlers (below). Without that check each gives what `fledge run` gives.
  - 17: the last digit of `sin` and `cos` of a constant in release (above); 16 of them were built with -fno-builtin and agree then.
  - 1: a changed test that each mode refuses alike with FDG0030; only the line differs, as one mode has a comment line more.
  - 1: "SELFCHECK failed", the fault of gen.py (below). 1 (seed 1798779489104): the program never closes its http streams and reaches the limit
    of 256. What it prints there changes from run to run, under `fledge run` as often as in release. With `http.close` a small copy is stable.
- Known crashes of the compiler on wrong programs, for 1.1: a generic struct that holds itself (`struct Box[T] { b: Box[int] }`) overflows
  the stack, src/shader/lower.rs:1037 panics in `fledge lsp` (#189 repairs it), and expressions with
  some thousand operators overflow the stack (#188). With `--target webgl2` or `glsl`, `count_leading_zeros` is wrong for some values from
  2^24 on (#193).
- Random programs on Linux and macOS (CI, efa24f3b), what they still report: clang's UBSan stops at each http and websocket handler, "call through
  pointer to incorrect function type" (H_CALL, w_call_handler): the types differ only in what the pointers point to. For 1.1 give them one type; until
  then add -fno-sanitize=function. "SELFCHECK failed" when skip equals stop is a fault of tools/difffuzz/gen.py. Changed copies of
  tests/ok/memory_model.fdg may answer differently each time. Not looked into: a program that ends with a stack overflow
  (FDG1009) crashes when it is built with ThreadSanitizer.
- The interpreter copies a vector or matrix for each argument of a function (776530b8, `Copies::expr` in src/values.rs), which was needed
  for right results: `transform` of bench/modules/vector takes about 1.4 times as long on the Mac, 1.6 on Windows; other modes are
  as before. For 1.1: no copy when the function neither changes nor keeps the parameter.
- lldb-dap hangs when the program that it debugs lies on an external disk: run tests/debug.sh with TMPDIR on the system disk.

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
- `build --release`, a long pure `map` (#182, for 1.1): `delete` of an item that a helper thread made stops a correct program with FDG1035,
  and the memory of the helpers stays until the program ends. `FLEDGE_THREADS=1` avoids the error (tried on 2 Jan, Linux x64, 200,000 items);
  `run`, `build` and `--interpret` are right.
- Release builds of chains with thousands of links take seconds. The playground will allow 85 `else if`, 50 links in other
  chains and 50 levels of nesting.
- Shader helpers take storage, workgroup and uniform arrays by name. They cannot return buffers or take local arrays,
  texture tables or mesh outputs. GPU buffers cannot contain pointers. Metal-only draw encoding is still missing.
- Windows, very large programs: `build --release` of 100,000 lines in 256 files fails (FDG0000, os error 206), as the names of all
  object files stand in one command line, which Windows limits to 32,767 characters. The way around at that size is a short path of the cache,
  `FLEDGE_CACHE=C:\f` (tried on 1 Jan; the program gives the right output). Repaired on claude/windows-many-objects, for 1.1.
- Windows, JIT: its code must lie within 2 GB of its data. `fledge run` of 1,000,000 lines stops in about half of the runs (400,000 lines:
  never). `fledge run --hot` (experimental) of a small program that holds 4 GB stopped taking edits in 2 of 4 runs with 60 edits each: a panic
  of cranelift-jit is printed and the process goes on without the new code; start it again. With 0.1 GB it did not happen in 6 runs, nor on Linux with
  4 GB in 10. Compiling scripts inside a host that holds up to 24 GB did not fail in 60 runs on either,
  though the same code is used there. For 1.1.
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
- 28 Dec: #61 and the shader work go into 1.0. 1.0 refuses `fn f() = g()` when a value would be dropped. The syntax for 1.1 is
  under "Plan for 1.1".
- 28 Dec: the benchmark run is in the night to 29 Dec after all, and the AIVERSE and nemi runners may be stopped for it.
- 31 Dec: the tables of 1.0 come from the Windows PC (bench/windows); those of the Mac of 18 to 24 Dec stay, with their dates and a note.
  This replaces the line of 27 Dec: tables from the Mac only.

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
`fn f(x: int) = x*x` needs no `-> int`; a body in `{ }` still does. For the second, 1.0 refuses
`fn f() = g()` when `g` gives a value (the owner, 28 Dec; #68), so that 1.1 can infer the type. The numbers and the risks are in
release-1.0-rev2/ROADMAP-1.0.md, "Release boundaries", with the other work for 1.1.

## AIVERSE ports

- Methods of the engine, about 2,300 lines: the output is the same as that of the C++ originals on random input, in every
  mode. Nine mistakes by agents, none of which compiled and gave a wrong result; the second batch (about 875 lines) had no
  compile errors. The fix for two exported types of one name is in main.
- Shaders: 1,034 of 1,039 blocks use only features Fledge has, 5 are left out by decision. 64 are ported and valid, 25
  compared with the originals on Metal.
- The engine's repository is read-only. Its algorithm libraries, rewritten in Fledge, may go into this repository with the
  MIT author line (owner, 22 Dec): packages/. All other code of the engine stays out.

## Waiting on the owner

1. A quiet Mac for each benchmark run: agree on the night with them, and ask again whether the runners may be stopped.
2. The written go-ahead to tag v1.0.0, after the readiness report.

## Rules

- Two ways into main: on the Mac `~/Projects/fledge-wt/land`, elsewhere a pull request that is merged when its CI is green. Take
  the newest main into the branch first. A change of a document alone need not wait for CI. The owner need not be asked for each merge. Never force-push main.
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
  Worktrees: `git worktree list`; the state of a branch is in its log and in QUEUE.md (the last notes there are of 26 Dec).
- `land` puts the branch of a worktree into main: rebase, build, fast tests, push. While `/tmp/fledge-land/HOLD` exists every
  landing waits; `/tmp/fledge-land/BROKEN` says who broke main and how, and then only `land --fix` works.
- New worktrees go to `/Volumes/KINGSTON/fledge-wt/TOPIC`. If KINGSTON is not mounted, stop: do not build elsewhere or prune worktrees.
- `job CMD` runs something heavy in a slot, `job --bench CMD` a measurement alone. All tests: `job bash tests/run.sh`.
- Final benchmarks: `bench/final.sh`, see "The benchmark run".
- Final random tests: `python3 tools/difffuzz/final.py prepare --commit HASH`, then
  `caffeinate -is python3 tools/difffuzz/final.py run`.
  For http and websocket: `FUZZ_SECONDS=14400 tests/fuzz.sh` (`FUZZ_JOBS=4` for more at once).
- Release: RELEASE-1.0.md, "Release itself". With the owner's yes, push the tag v1.0.0 and check its release run
  (`release_evidence.py check --tag v1.0.0`). Its draft job attaches the standings of the benchmarks
  (bench/losses.py); the draft is not published.
