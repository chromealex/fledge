# Hardening for 1.0: fuzzing log

Goal (RELEASE-1.0.md): no known miscompiles; the differential fuzzer runs at least 24 hours in total over all
modules with nothing new; every finding is fixed and kept as a test.

## Fuzzers (tools/difffuzz)

| Fuzzer | What it does |
|---|---|
| `gen.py` + `run.py` | Random well-typed programs (ints with overflow checks, long/u64/i128/u128, f32/f64, strings with `$"..."`, `@"..."`, arrays, compact `[u8]`/`[i16]` arrays, maps, structs and value structs, enums, `T?`, `T!`, `T!E`, generics, lambdas and fn values, loops with break/continue, keep loops, big loops, `parallel for`, `parallel { }`, `spawn`/`wait`, channels, consts, shadowing, and calls into json, csv, regex, url, html, encoding, unicode, math, crypto, collections, random). Each runs in 7 modes: JIT, bytecode VM, closure interpreter (`FLEDGE_TREE=1`), `fledge build`, `build --release`, the release binary with `FLEDGE_NO_ASM=1`, and every 4th program the release C under ASan+UBSan. Output, exit code and runtime error code and line must agree. Failing programs are reduced (`reduce.py`). |
| `parsefuzz.py` | Mutated sources (all .fdg of the repo and generated programs): `fledge check`, `fmt --check` and `outline` must never panic or hang. |
| `decfuzz.py` | Mutated inputs for the decoders (json parse/read, csv, regex, url, base64/hex, html templates, unicode, toml/.env) through `decoders.fdg`, in the JIT, VM, interpreter, both builds, NO_ASM and ASan+UBSan. |
| tests/fuzz.sh (earlier) | http request parser and websocket frames under ASan+UBSan. |

Keep them running: `tools/difffuzz/campaign.sh HOURS [OUT]` (3 cores for programs, 1 core alternating front end
and decoders, `nice -n 10`); `tools/difffuzz/report.py OUT` prints the table below for a run.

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
| - | coordinator | u32 items/fields wrapped at 32 bits in every mode once a program used vector types (found by spec-freeze; all modes agreed, so a differential fuzzer could not see it) | cherry-picked 2ca7296 from claude/spec-freeze; run.py got mode `meta` (the same program plus a file of GPU code: output must not change) and gen.py second files mixing a kernel, vectors and sized ints | tests/ok/values.fdg |

Not findings (generator or harness, fixed there): output of spawned functions that print (order), endless
recursion after reduction, strings that double every round (capped by `g_cut`, output capped at 4 MB),
interpreters slower than 20 s on mutated seeds (retried with 120 s).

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
