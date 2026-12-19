# Hardening for 1.0: fuzzing log

Goal (RELEASE-1.0.md): no known miscompiles; the differential fuzzer runs at least 24 hours in total over all
modules with nothing new; every finding is fixed and kept as a test.

## Fuzzers (tools/difffuzz)

| Fuzzer | What it does |
|---|---|
| `gen.py` + `run.py` | Random well-typed programs (ints with overflow checks, long/u64/i128/u128, f32/f64, strings with `$"..."`, `@"..."`, arrays, compact `[u8]`/`[i16]` arrays, maps, structs and value structs, enums, `T?`, `T!`, `T!E`, generics, lambdas and fn values, loops with break/continue, keep loops, big loops, `parallel for`, `parallel { }`, `spawn`/`wait`, channels, consts, shadowing, and calls into json, csv, regex, url, html, encoding, unicode, math, crypto, collections, random). Each runs in 7 modes: JIT, bytecode VM, closure interpreter (`FLEDGE_TREE=1`), `fledge build`, `build --release`, the release binary with `FLEDGE_NO_ASM=1`, and every 4th program the release C under ASan+UBSan. Output, exit code and runtime error code and line must agree. Failing programs are reduced (`reduce.py`). |
| mode `vmasan` | Every 4th program also in the VM of a compiler whose C code (runtime.c, vm.c, std) has ASan; freed regions are poisoned there (build found by the memory-footprint agent). Not seen by it: loads and stores of the closure interpreter and of JIT code. |
| `parsefuzz.py` | Mutated sources (all .fdg of the repo and generated programs): `fledge check`, `fmt --check` and `outline` must never panic or hang. |
| `decfuzz.py` | Mutated inputs for the decoders (json parse/read, csv, regex, url, base64/hex, html templates, unicode, toml/.env) through `decoders.fdg`, in the JIT, VM, interpreter, both builds, NO_ASM and ASan+UBSan. |
| `run.py` seeds | Every 4th program is a test of tests/ok with a few numbers changed (asserts become prints), in the same modes. |
| mode `meta` | The program again with a file of GPU code (a kernel, vectors) that main touches: the output must not change (found nothing alone, made for the u32/vector bug that all modes shared). |
| `lspfuzz.py` | Sessions of `fledge lsp`: mutated sources opened and changed, hover, definition, completion, symbols, formatting and code actions at any position (past line ends, inside characters of several bytes), broken JSON-RPC among them; no panic, death or hang. |
| `public.py` | The ports of bench/public (tests.txt) with smaller sizes and cut or changed standard input, in 6 modes (with the expected output at the suite sizes). Waits for bench/public on main; tried on the claude/bench-public branch. |
| `racefuzz.py` | Arrays with a second name (21 ways: through an array, struct, map, closure, match ...), changed on several threads under that name; programs that `fledge check` accepts run under ThreadSanitizer. `--all` tries each way alone. Not in campaign.sh yet: the checker has known holes (being closed by the semantics work, src/check/shared.rs), so it reports at once. |
| tests/fuzz.sh (earlier) | http request parser and websocket frames under ASan+UBSan. |

Keep them running: `tools/difffuzz/campaign.sh HOURS [OUT]` (3 cores for programs, 1 core taking turns between
front end, decoders, `fledge lsp` and, once bench/public exists, the public benchmark ports; `nice -n 10`; all of it
stops while a benchmark of the job slots runs); `tools/difffuzz/report.py OUT` prints the table below for a run.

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
| - | coordinator | u32 items/fields wrapped at 32 bits in every mode once a program used vector types (found by spec-freeze; all modes agreed, so a differential fuzzer could not see it) | cherry-picked 2ca7296 from claude/spec-freeze; run.py got mode `meta` (the same program plus a file of GPU code: output must not change) and gen.py second files mixing a kernel, vectors and sized ints | tests/ok/values.fdg |

Memory (coordinator, 18 Dec): the owner saw a release binary of run.py at ~99 GB and an ASan one at ~360 GB around
10:30-10:42 UTC. Every program of that window (the end of camp7: two workers took 12 and 7 minutes per few programs
then, and the start of camp8, 130 programs per worker) was generated again from its seed and run in release, the
JIT, the interpreter and under ASan: none went above 0.6 GB (the biggest prints 51 MB of text; one, a mutated test
with `i += 0`, is an endless loop at 1 MB). Not reproduced. For scale: every Fledge program reserves ~390 GB of
address space for its arenas and an ASan build ~20 TB (`ps -o vsz`), while using a few MB.

Not findings (generator or harness, fixed there): output of spawned functions that print (order), endless
recursion after reduction, strings that double every round (capped by `g_cut`, output capped at 4 MB),
interpreters slower than 20 s on mutated seeds (retried with 120 s). In camp9 also: timeouts of time that passed while
the fuzzers were stopped (all 4 decoder findings, the LSP hang and 8 of the 16 signatures of programs; each replays
clean), endless recursion that a release build turns into a loop (SPEC.md allows it) or that goes deeper in the
interpreters, and a release binary of the program before that was run when a build timed out. Now: time is counted only
while the fuzzer runs (clock.py), slow modes are tried again with six times the time, FDG1009 in one mode needs the
same output up to there, old binaries are deleted, and a reduction ends after 15 minutes.
"AddressSanitizer: unable to unmmap" (4 times) was ASan itself: when a thread ends it unmaps the signal stack of the
thread, which is memory that runtime.c got from malloc (now use_sigaltstack=0).

## Hours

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
| 2026-12-18 | programs (camp6) | 1.30 | 704 (166 with ASan) | none |
| 2026-12-18 | front end (camp6) | 0.43 | 59 700 | #10 |
| 2026-12-18 | lsp (trials) | 0.08 | 12 650 sessions, 231 000 requests | #8, #9 |
| 2026-12-18 | programs (camp7, camp8 so far) | 1.59 + 2.07 | 743 + 1 168 (182 + 281 with ASan) | #11 |
| 2026-12-18 | front end, decoders (camp7, camp8) | 0.58 + 0.50, 0.03 + 0.18 | 219 000; 918 000 | none new |
