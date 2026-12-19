# Hardening for 1.0: fuzzing log

Goal (RELEASE-1.0.md): no known miscompiles; the differential fuzzer runs at least 24 hours in total over all
modules with nothing new; every finding is fixed and kept as a test.

## Fuzzers (tools/difffuzz)

| Fuzzer | What it does |
|---|---|
| `gen.py` + `run.py` | Random well-typed programs (ints with overflow checks, long/u64/i128/u128, f32/f64, strings with `$"..."`, `@"..."`, arrays, compact `[u8]`/`[i16]` arrays, maps, structs and value structs, enums, `T?`, `T!`, `T!E`, generics, lambdas and fn values, loops with break/continue, keep loops, big loops, `parallel for`, `parallel { }`, `spawn`/`wait`, channels, consts, shadowing, and calls into json, csv, regex, url, html, encoding, unicode, math, crypto, collections, random). Each runs in 7 modes: JIT, bytecode VM, closure interpreter (`FLEDGE_TREE=1`), `fledge build`, `build --release`, the release binary with `FLEDGE_NO_ASM=1`, and every 4th program the release C under ASan+UBSan. Output, exit code and runtime error code and line must agree. Failing programs are reduced (`reduce.py`). |
| mode `vmasan` | Every 4th program also in the VM of a compiler whose C code (runtime.c, vm.c, std) has ASan; freed regions are poisoned there (build found by the memory-footprint agent). Not seen by it: loads and stores of the closure interpreter and of JIT code, so it does not report finding 7, which only different output shows (control by the same agent). |
| `parsefuzz.py` | Mutated sources (all .fdg of the repo and generated programs): `fledge check`, `fmt --check` and `outline` must never panic or hang. |
| `decfuzz.py` | Mutated inputs for the decoders (json parse/read, csv, regex, url, base64/hex, html templates, unicode, toml/.env) through `decoders.fdg`, in the JIT, VM, interpreter, both builds, NO_ASM and ASan+UBSan. |
| `run.py` seeds | Every 4th program is a test of tests/ok with a few numbers changed (asserts become prints), in the same modes. |
| mode `meta` | The program again with a file of GPU code (a kernel, vectors) that main touches: the output must not change (found nothing alone, made for the u32/vector bug that all modes shared). |
| `lspfuzz.py` | Sessions of `fledge lsp`: mutated sources opened and changed, hover, definition, completion, symbols, formatting and code actions at any position (past line ends, inside characters of several bytes), broken JSON-RPC among them; no panic, death or hang. |
| `public.py` | The ports of bench/public (tests.txt) with smaller sizes and cut or changed standard input, in 6 modes (with the expected output at the suite sizes). Waits for bench/public on main; tried on the claude/bench-public branch. |
| `racefuzz.py` | Arrays with a second name (21 ways: through an array, struct, map, closure, match ...), changed on several threads under that name, also by the jobs of a graph; programs that `fledge check` accepts run under ThreadSanitizer. `--all` tries each way alone. Not in campaign.sh yet: the checker has known holes (being closed by the semantics work, src/check/shared.rs), so it reports at once. |
| `hotfuzz.py` | Programs that write a new version of themselves while they run under `--hot`: another body for a function that gets data from before a loop and from its round. All data must be there after the reload, or the program restarts. |
| tests/fuzz.sh (earlier) | http request parser and websocket frames under ASan+UBSan. |

Keep them running: `tools/difffuzz/campaign.sh HOURS [OUT]` (active hours: pauses for benchmarks do not count; 3 cores for programs, 1 core taking turns between
front end, decoders, `fledge lsp`, edits of running programs and, once bench/public exists, the public benchmark ports; `nice -n 10`; all of it
stops while a benchmark of the job slots runs, see `quiet.py` and OUT/pauses.jsonl); `tools/difffuzz/report.py OUT` prints the table below for a run.

## Findings and fixes

| # | Found by | What | Fix | Test |
|---|---|---|---|---|
| 1 | parsefuzz | `fledge check` panicked (index out of bounds in parser.rs) on a file ending inside the types of an enum variant | `Parser::next()` stops at the end of file; all 14 raw `self.t[self.i + 1]` use it (0e2b25c) | tests/front_fuzz.sh, tests/fuzz/front/enum_eof.in |
| 2 | difffuzz (ASan, then all modes) | `parallel for` over no items gave garbage for its `long` sums: the sum array came from arena memory that was not cleared (visible after a function freed its region) | runtime.c `tn_par_for`: sums of an empty range are zeroed like the others (5004864) | tests/ok/fuzz.fdg |
| 3 | decfuzz (UBSan, release vs JIT) | `unicode.nfc` with a byte that is not UTF-8 before combining marks: the byte went into the part to normalise as code point 0xFFFFFFFF, read past the class table and wrote 4 bytes for 1 (crash FDG1009 in builds, other output in the JIT) | std/unicode.c: a bad byte ends the part; `un_ccc` bounds-checks (be23dcc) | tests/ok/fuzz.fdg, tests/dec_fuzz.sh, tests/fuzz/dec/ |
| 4 | parsefuzz | panic in diag.rs: the span of an unknown escape (`"\é"`) ended inside a character | lexer span covers the whole character; `pos()` rounds down to a boundary (82843a6) | tests/fuzz/front/escape_utf8.in |
| 5 | parsefuzz | panic in shader/layout.rs: two buffer structs of one name (FDG0004) checked against each other's fields | skip the field when the entry has fewer (ec5c4f8) | tests/fuzz/front/layout_twice.in |
| 6 | parsefuzz | panic in shader/emit.rs `field_span` for the same reason, at an entry point parameter | `fields.get(k)` (8c6365e) | tests/fuzz/front/entry_twice.in |
| 7 | public.py (fannkuch-redux port, checksum in `--interpret`), then run.py (generated program) | the interpreter and the VM lost a struct or a value enum (`T?`, enum with data) that a call returned after making an array: since value structs (main, 2026-12-18) such a call counts as tidy and frees all it made on return; compiled code returns the struct by value, the interpreters keep it on the heap, so it was freed and the next call wrote over it (every slot showed the last result) | `Facts::heap` for the interpreters: no struct or enum counts as a value there (8c31b34) | tests/ok/fuzz.fdg (two tests) |
| 8 | lspfuzz | `fledge lsp` completion after a character of several bytes before a dot sliced inside it | the name before the dot starts after that whole character (ad880ad) | tests/fuzz/lsp/completion_utf8.jsonl (tests/front_fuzz.sh replays it) |
| 9 | lspfuzz, then also `fledge check` | a constant that uses a constant whose check failed (`const A = G` then `const B = A == Color.Green`) hit `unreachable!` in constant folding | constants that use a value of type Err are not folded (56f9f8d) | tests/fuzz/front/const_after_bad.in |
| 10 | parsefuzz | `len(filter(f))` / `sum(map(a))` with one argument inside: the rewrite to `count`/`sum(a, f)` read a second argument | rewrite only calls with two (64ecc88) | tests/fuzz/front/filter_one_arg.in |
| 11 | run.py (tests/ok/parallel.fdg with `build(depth - 2)`) | endless recursion inside `parallel { }` killed built programs (always) and the JIT (mostly) with SIGILL instead of FDG1009 on macOS: the guards of parallel code were left by `siglongjmp` without the signal mask, so macOS kept the thread's alternate signal stack marked in use and could not run the handler of the next overflow | on macOS those two guards save the mask (8fcd61f); the JIT still ends with SIGILL in about 1 run of 16 (open) | tests/stack.sh |
| 12 | run.py (generated program) | release builds on arm64: `max(-0.0, x)`, `min(0.0, x)` and `if x<0.0 { m = x }` gave the zero of the other sign for x = 0.0 or -0.0: clang (Apple 17, LLVM 22) makes fminnm/fmaxnm of a select that compares with `<` or `>` against a constant zero, and those order -0.0 below 0.0 | runtime.c `tn_lt`, `tn_min`, `tn_max`: a constant zero side is compared with the smallest number next to it, which is the same for every x; cgen.rs uses them for floats | tests/ok/fuzz.fdg (the `if` form was found by the semantics agent) |
| 13 | run.py mode `meta` | in a program with vector types `b[0] += (-166)` on a `[u32]` or a u32 field stored the value wrapped at 32 bits, in every mode, instead of FDG1017 (the reading side was fixed before, see below) | shader/lower.rs `place`: outside GPU code such a place is left to the checker | tests/ok/fuzz.fdg, tests/shader_u32.sh |
| 14 | lspfuzz | `fledge lsp` hover on a field of a struct that has none (while the file has errors) panicked in lsp.rs | no hover there | tests/fuzz/lsp/hover_no_field.jsonl |
| 15 | run.py, then by hand | the rest of #11: the JIT still died with SIGILL in 3 to 30% of the runs of endless recursion in `parallel { }`, builds more rarely, and an `http.serve` program on macOS died at the second request whose handler recursed without end on the same thread. macOS counts a thread as on its signal stack until the handler returns, so after a jump out of the handler the next overflow has no stack for it. The fix of #11 relied on `longjmp` to reset that; it takes the new state from a word of the buffer that `setjmp` does not write | on macOS the handlers of stack overflows and of trap instructions always return, into `_longjmp` or `tn_panic`; a guard is set only after its buffer is filled | tests/stack.sh (JIT too, 12 runs each), tests/net/check.py |
| 16 | replay of #15 under ASan and UBSan | the new handlers of #15 read the context of the signal through its type, which asks for 16-byte alignment while the kernel gives 8 (undefined behaviour; no wrong result seen). In ASan builds, where `_longjmp` is a function of ASan that uses the stack, they also overwrote live variables (SIGSEGV or no end) | runtime.c `tn_regs_of` (memcpy), and in ASan builds the stack pointer on the dead part of the stack | tests/stack.sh (sanitizer build of the parallel recursion, macOS) |
| 17 | selfhost work by hand; missed by parsefuzz | `fledge check` panicked on a template of JavaScript with an unclosed `${` (nothing or a character of several bytes after it), and the fix for `` `a${x` `` lost the x | lexer.rs `template`: without a `}` the value is the rest of the text. parsefuzz now makes templates and cuts them; it finds the old bug within two minutes, and plant.py checks that | tests/front_fuzz.sh, tests/fuzz/front/template_open*.in |
| 18 | run.py (functions given to timers) | `receive` in `main` right after the first `jobs.after` stopped with FDG1020 "deadlock", although the timer would have sent: the scheduler thread counted as one that can go on only once it ran | the fix of 8f23a107, made for websocket servers at the same time, covers it: threads of modules count before they start | tests/net/wait.fdg for servers, tests/net/ok/wait_for_timer.fdg for timers |
| 19 | CI (Windows, tests/net/check.py) | a server on Windows ended without a message at a later stack overflow of one of its threads: Windows takes the guard page away with each overflow, and only `fledge test` set it again | `tn_stack_again` in runtime.c (claude/win-guard-page) | tests/stack.sh; tests/net/check.py asks 40 times (written for the same fault on macOS) |
| 20 | CI (Linux, tests/modules.sh) | the compiler overflowed its stack on functions in an array, a map or structs that call each other out of it, in a program that gives a function value to a thread: the new check of shared data (src/check/shared.rs) followed them without end | 67c62253 follows each once | tests/ok/function_values_table.fdg; `gen.py` makes such tables: 37 of 60 crashed the compiler before, 0 of 200 after |
| 21 | run.py (ThreadSanitizer) | a data race in the first search for a text when several threads do it at once: each finds out what the processor can and notes it, always the same | `tn_simd_level` is read and written atomically | tests/threads.sh "search": 12 of 20 runs raced before, 0 of 20 after |
| 22 | semantics, by reading (run.py had missed it) | texts, arrays, maps and structs that `parallel for` stores into slots made before an outer loop were freed after the round | 63f89645 | `gen.py` `keep_stmt` (stores into older data, reached in 14 ways, read after the loop): 18 of 80 programs fail before, 0 of 80 after |
| 23 | semantics, by reading (run.py had missed it) | large arrays and maps that a loop in a task, part, job, handler or timer gets from elsewhere and grows were freed with the wrong region; also slots written in an arm of a `match` | 9d37c321; ASan builds stop where the record of large data is in the wrong region | `gen.py` `grow_stmt` (4 of 60 failed before), `mixed_stmt` (7 of 40), and the arms in `keep_stmt` (24 of 24); 0 after |
| 24 | by reading, after a hint of semantics; win-core found it at the same time | a loop that replaces a value in older data freed large arrays and all maps at the store, while the round still read the old value, and freed parts twice when the round then stored into the old value: wrong results or a crash in every compiled mode, since 4e635e2f | 395bc97e: freed at the start of the next round, with the parts the value has then | tests/ok/replaced.fdg; `gen.py` `replace_stmt` (20 of 40 failed before, 0 of 200 after) |
| 25 | memory-footprint, by reading (run.py had missed it) | a text made by a part of `parallel { }` on another thread and kept by the loop around it was freed with its round | 0cd9f7ca; ASan builds stop at a kept text of no region (fd936f52) | `gen.py` `parts_stmt` (29 of 60 failed before) and the way "lines" in `keep_stmt`; 0 after |
| 26 | fuzz.py (camp12) | the checker crashed on an `if` whose condition has only literals of types that do not fit, `if "a" == 1`: it worked out the value after it had reported the error | 548e3b56 | `tests/conditional.sh` |
| 27 | run.py (camp12, ThreadSanitizer) | several tasks that ran `parallel` for the first time at once read the number of threads while one of them wrote it; one could see it half set, and the pool then started without threads | "The number of threads is found out without a data race" | `tests/threads.sh` (with `--tsan`) |
| - | coordinator | u32 items/fields wrapped at 32 bits in every mode once a program used vector types (found by spec-freeze; all modes agreed, so a differential fuzzer could not see it) | cherry-picked 2ca7296 from claude/spec-freeze; run.py got mode `meta` (the same program plus a file of GPU code: output must not change) and gen.py second files mixing a kernel, vectors and sized ints | tests/ok/values.fdg |

Memory (coordinator, 18 Dec): the owner saw a release binary of run.py at ~99 GB and an ASan one at ~360 GB around
10:30-10:42 UTC. Every program of that window (the end of camp7: two workers took 12 and 7 minutes per few programs
then, and the start of camp8, 130 programs per worker) was generated again from its seed and run in release, the
JIT, the interpreter and under ASan: none went above 0.6 GB (the biggest prints 51 MB of text; one, a mutated test
with `i += 0`, is an endless loop at 1 MB). Not reproduced. For scale: every Fledge program reserves ~390 GB of
address space for its arenas and an ASan build ~20 TB (`ps -o vsz`), while using a few MB.

Not findings (generator or harness, fixed there): output of spawned functions that print (order), endless
recursion after reduction, strings that double every round (capped by `g_cut`, output capped at 4 MB),
interpreters slower than 20 s on mutated seeds (retried with 120 s). In camp9 also, each replayed:
- All 4 decoder findings and the LSP hang: timeouts of time that passed while the fuzzers were stopped. The decoder
  inputs ran 25 times each in all 7 modes with no difference.
- Programs, timeouts: 324034b651, ca47390ab0, 878449477b, e59d47ac72 replay clean (the last two ran the release binary
  of the program before when a build timed out). 9e1cbd9bea, c5ab6a2dad and ffedeb94a7 are slow in every replay: the
  last one builds a tree of 2^32 nodes, and release gives the error of the ASan build (FDG1017) after a minute.
- FDG1009: 4b94c456bb, 556f9190dd, 7542361717, a2940746f3. A release build turns endless recursion into a loop
  (SPEC.md allows it) or a mode goes deeper.
- "AddressSanitizer: unable to unmmap" (6a135c66d0, c5ab6a2dad): ASan itself. When a thread ends it unmaps the signal
  stack of the thread, which is memory that runtime.c got from malloc (now use_sigaltstack=0).
- The replay of ee9aef8050 (finding 15) showed finding 16, and one output in 14 without the line that a `parallel { }`
  prints after the line that fails: scheduling decides whether that still runs.

The harness now: time is counted only while the fuzzer runs (clock.py), slow modes are tried again with six times the
time, FDG1009 in one mode needs the same output up to there, programs with `parallel` that fail with the same error at
the same place may differ in how far the output got, an ASan run that ends where all other modes time out is no
difference, old binaries are deleted, and a reduction ends after 15 minutes.

## What the earlier campaigns could not see

None of the hours below count towards the 24 clean hours of 1.0. They found bugs, but "no findings" in them says less
than it seems:

- **Crashes looked like deep recursion.** The handlers of Fledge programs report a bad memory access as FDG1009
  "stack overflow", like real recursion. When every mode made the same bad access, all of them agreed and nothing was
  reported or recorded. All campaigns up to camp10 had this hole, in the programs and in the decoders. Since then
  `faults.c` (macOS) compares the address with the stack of the thread, and an access outside of it is a crash.
  All 29 921 programs of camp6 to camp9 were made again from their seeds and run under it (JIT only): the compilers of
  then crashed on one, with the illegal instruction of the macOS handlers that is fixed since; the one of camp10 on none.
- **Accesses that do not fault**, such as a read of freed memory that is still mapped, are seen only under ASan: in
  release code and in the VM, for every 4th program. Code of the JIT, of `fledge build` and of the closure interpreter
  has no such check.
- **Data races** were seen only when they changed the output. Since camp10 every 4th program that has threads also
  runs under ThreadSanitizer (release code).
- **A worker that died** ended with exit code 0 and an empty log. It did not happen in camp6 to camp10: the statistics
  of every worker grow to the end. Campaigns before camp6 left no statistics, so nobody can tell. Now it fails the run.
- **No function values were handed to `spawn`, timers and servers.** That they shared captured data with a function that
  had returned was found by hand. Now `gen.py` makes them; the compiler from before that fix fails 8 of 24 such programs.
- **No loop changed the items of an array in place.** Until 19 December 2026 every `parallel for` of `gen.py` wrote into
  slots (`out[i] = ...`) or sums. None went over the items themselves (`parallel for e in es { e.x = ... }`), with any kind
  of field. One seed file does (tests/ok/value_mutable.fdg), but there all items get the same values. So the comparisons of the interpreter with compiled code, and ThreadSanitizer, say nothing about such loops.
  A generator for them, which compares with the same program run in order, exists and follows with its first results.

`plant.py` shows that the fuzzers find what they should: it builds a compiler with known bugs in it, one or more for
each fuzzer, and fails when one is not found.

## The final run

It decides about 1.0: 24 active hours on each of 14 cores, on the frozen commit, with nothing new. Two more cores reduce
and replay findings, so that the others go on. The expected length is 24 active hours per counting core, about 27 hours on
the clock of a quiet Mac. No other agent runs meanwhile; a benchmark of the job slots stops all of it (`quiet.py`) and only makes it longer. Only time in which a fuzzer really ran counts (`clock.py`).

In a clean worktree at the frozen commit:

    python3 tools/difffuzz/plant.py                              # all planted bugs found, or stop here
    python3 tools/difffuzz/final.py prepare --commit HASH        # builds, checks the commit and the disks
    caffeinate -is python3 tools/difffuzz/final.py run           # goes on where it was after a stop
    python3 tools/difffuzz/final.py status                       # at any time; says PASSED only with all hours

10 cores run programs, and one each aliases in parallel code, decoders, front end and `fledge lsp`. A worker without
progress for 20 minutes raises an alarm, and a run with an alarm, a finding or an error of the harness has not passed.
A fix after the freeze makes a new commit, and the hours start again.

## Hours

Core-hours up to camp5 and of the trials are wall-clock time, so too high by an unknown part. From camp6 on they are
active time: steps of the statistics longer than 150 s (the Mac paused, or a reduction ran) are left out, which is a
lower bound. Earlier reports gave the wall clock: for camp9 80.0 h instead of 29.6.

| Date | Target | Core-hours | Programs / inputs | New findings |
|---|---|---|---|---|
| 2026-12-18 | programs, first try (generator bugs fixed on the way) | 1.08 | 762 (109 with ASan) | #2 |
| 2026-12-18 | front end | 0.08 | ~24 000 | #1 |
| 2026-12-18 | decoders | 0.04 | 5 200 | #3 |
| 2026-12-18 | programs (camp1, camp2) | 2.16 | 1 112 (278 with ASan) | none new (meta: line 0 of FDG1010; slow interpreters) |
| 2026-12-18 | front end (camp1, camp2) | 0.86 | 253 000 | #4, #5, #6 |
| 2026-12-18 | programs (camp3; tests/ok seeds added) | 1.61 | 1 183 (292 with ASan) | #7 |
| 2026-12-18 | front end, decoders (camp3) | 0.53 | 156 000 + 179 000 | none |
| 2026-12-18 | public ports (trial, bench-public branch) | 0.08 | 64 | #7 |
| 2026-12-18 | programs, front end (camp4, camp5) | lost | - | the build folders moved to the external disk at 12:07 and took the statistics along; not counted |
| 2026-12-18 | lsp (trials) | 0.08 | 12 650 sessions, 231 000 requests | #8, #9 |
| 2026-12-18 | programs (camp6, camp7, camp8) | 1.23 + 1.18 + 3.54 | 704 + 743 + 2 115 (862 with ASan) | #11 |
| 2026-12-18 | front end (camp6, camp7, camp8) | 0.43 + 0.45 + 0.58 | 59 720 + 95 728 + 130 568 | #10 |
| 2026-12-18 | decoders (camp7, camp8) | 0.03 + 0.45 | 36 600 + 1 548 900 | none |
| 2026-12-18 | lsp (camp8) | 0.40 | 32 911 sessions | none |
| 2026-12-18/19 | programs (camp9, 20 h) | 18.40 | 25 478 (6 183 with ASan) | #12, #13, #15 |
| 2026-12-18/19 | decoders (camp9) | 3.72 | 19 929 600 | none |
| 2026-12-18/19 | front end (camp9) | 4.10 | 1 440 629 | none |
| 2026-12-18/19 | lsp (camp9) | 3.37 | 688 371 sessions | #14 |
| 2026-12-19 | programs, front end, decoders (camp10, stopped for the new harness) | 2.32 + 0.50 + 0.27 | 1 205 + 26 956 + 470 100 | none |
| 2026-12-19 | trial of `final.py prepare` (about half an hour) | not counted | - | unknown: its folder was deleted with a build folder before anybody read it. Not a clean run. Since then findings lie outside of `target` |
| 2026-12-19 | programs (camp11a, camp11, camp12) | 0.45 + 1.86 + 5.09 | 117 + 548 + 1 518 (522 with ASan) | a race in the number of threads, 2724b6e222 (repaired in dfdc00f0), and timeouts |
| 2026-12-19 | front end, decoders (camp11a, camp11, camp12) | 1.15 + 0.89 | 115 580 + 1 732 200 | a panic of `check` (8a3830199e) and exit code 6 (26 inputs), none of them on main any more |
| 2026-12-19 | lsp, public ports (camp12) | 0.50 + 0.10 | 14 288 sessions + 39 | none |
| 2026-12-19 | edits of running programs (camp12) | 0.50 | 4 679 | 11 times "no reload", see below |

Unexplained: in 11 programs of `hotfuzz.py` the new version was never loaded within the time of the run, on a machine
with a load of 100. The harness then started such a program up to three times more and still counted it. Replayed with 100
others, three times each, on the same compiler and on the one that compares what the files say: no reload was lost. It may
have been the loss that this compiler no longer has (a file saved while the program is compiled), but nothing proves it.
`hotfuzz.py` no longer tries again, so the next one shows. Replay: `hotfuzz.py --fledge PATH --seed N --count K+1`, where
the finding is called N*1000+K (findings/*/hot/findings); the last program of the run is the one.

No fault of Fledge: a process of 64 GB on 19 December was a program of the fuzzer. A changed number turned `deep(1000+r, 3)`
into `deep(1000+r, 255)`, and that calls itself twice. `run.py` now changes depths by at most one and lets no change make a
program more than 32 times larger; `reduce.py` never takes away the line that ends a loop.
