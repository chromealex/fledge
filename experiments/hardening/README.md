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
| 1 | parsefuzz | `fledge check` panicked (index out of bounds in parser.rs) on a file ending inside the types of an enum variant | `Parser::next()` stops at the end of file; all 14 raw `self.t[self.i + 1]` use it | tests/front_fuzz.sh, tests/fuzz/front/enum_eof.in |
| 2 | difffuzz (ASan, then all modes) | `parallel for` over no items gave garbage for its `long` sums: the sum array came from arena memory that was not cleared (visible after a function freed its region) | runtime.c `tn_par_for`: sums of an empty range are zeroed like the others | tests/ok/fuzz.fdg |
| 3 | decfuzz (UBSan, release vs JIT) | `unicode.nfc` with a byte that is not UTF-8 before combining marks: the byte went into the part to normalise as code point 0xFFFFFFFF, read past the class table and wrote 4 bytes for 1 (crash FDG1009 in builds, other output in the JIT) | std/unicode.c: a bad byte ends the part; `un_ccc` bounds-checks | tests/ok/fuzz.fdg, tests/dec_fuzz.sh, tests/fuzz/dec/ |

## Hours

| Date | Target | Core-hours | Programs / inputs | New findings |
|---|---|---|---|---|
| 2026-12-18 | programs, first try (generator bugs fixed on the way) | 1.08 | 762 (109 with ASan) | #2 |
| 2026-12-18 | front end | 0.08 | ~24 000 | #1 |
| 2026-12-18 | decoders | 0.04 | 5 200 | #3 |
