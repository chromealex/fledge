# Flagship: logscope in Fledge and in Rust

One realistic program, written the usual way in both languages, measured on everything an agent pays for:
run time, memory, size, build time, source tokens, and how many of its typical mistakes the tools repair.

## The program

`logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]` reads three inputs and prints one JSON report:

- `access.jsonl`: 1.2 million requests as JSON lines (290 MB), some lines torn;
- `app.csv`: 1 million application log rows (77 MB), with quoted fields, commas and quotes in messages, some rows cut;
- `users.db`: a SQLite table of 24,000 users (plan, country).

It parses every line into a struct, skips crawlers by regex, normalises paths to routes by regex (`/users/42` to
`/users/:id`), and adds up 64 chunks on all cores: per route (count, errors, bytes, latency p50/p90/p99/max), per
hour, per status, per user (with every request time). The CSV messages go through three regexes (timeouts by
target, failed logins by user with distinct IPs, slow queries by kind with percentiles). Then it joins the users
with the SQLite table (top users, plans, countries), cuts each user's requests into sessions (30 minutes of
silence; sorted per user, in parallel) and prints 1,000 lines of pretty JSON.

| | Fledge | Rust |
|---|---|---|
| source | [fdg/logscope.fdg](fdg/logscope.fdg) | [rs/src/main.rs](rs/src/main.rs), [rs/Cargo.toml](rs/Cargo.toml) |
| libraries | standard modules `json`, `regex`, `csv`, `sqlite`, `cli` | serde + serde_json, regex, csv, rusqlite (system libsqlite3), rayon; std `HashMap`, args by hand |
| parallel | `parallel for` over 64 chunks into slots, merged after | `par_chunks(..).map(..).reduce(..)` |
| tests | 3 `test` blocks | 3 `#[test]` |

Both print the same report byte for byte: [same.sh](same.sh) checks three option sets, and bench.py checks
every timed run against the Rust report. `python3 bench/flagship/gen.py DIR` makes the data (seeded; not in git).
Rust is built with `lto = "thin"`, `codegen-units = 1`; it is formatted by rustfmt and has no clippy warnings.

## Results

`python3 bench/flagship/bench.py 5` (writes [results.json](results.json)), then `python3 bench/flagship/tables.py`.
Apple M3 Ultra (28 cores), macOS 15.6, rustc 1.99.1, Apple clang 17, 18 December 2026. The machine was shared
with other jobs (load average 25 to 30 during the runs; measured again after all merges), so every number is the best of 5 runs, with the versions
alternating run by run; memory is the median. Treat differences under ~15% as noise.

🟢 best in row, 🔴 worst in row; values within 3% of each other count as a tie.

Run time in seconds, whole program (read, parse, aggregate, join, print):

<!-- chart: flagship-run unit=" s" title="logscope run time" caption="M3 Ultra, macOS 15.6, 2026-12-18, load ~26, best of 5" -->
![logscope run time](../charts/flagship-run.svg)

| | Fledge release | Fledge fast | Rust |
|---|---:|---:|---:|
| all cores | 🟢 **0.647** | 0.86 | 🔴 1.06 |
| 1 thread | 🟢 **2.03** | – | 🔴 2.1 |

Peak memory in MB:

<!-- chart: flagship-memory unit=" MB" title="logscope peak memory" caption="M3 Ultra, macOS 15.6, 2026-12-18, load ~26" -->
![logscope peak memory](../charts/flagship-memory.svg)

| | Fledge release | Fledge fast | Rust |
|---|---:|---:|---:|
| all cores | 806 | 806 | 797 |
| 1 thread | 🔴 790 | – | 🟢 **713** |

Fledge rows measured again on claude/memory-footprint (median of 3, same data; Rust from the run above): was
2000 / 1999 / 1983 MB before loops freed json.read results per round and split stopped holding the file twice.

Without machine code (no Python or other scripting version was written, so this table has Fledge only):

<!-- chart: flagship-interp unit=" s" title="logscope without a native build" caption="M3 Ultra, macOS 15.6, 2026-12-18, compile time included" -->
![logscope without a native build](../charts/flagship-interp.svg)

| | Fledge run (JIT) | Fledge interp |
|---|---:|---:|
| all cores, s | 🟢 **0.945** | 🔴 2.28 |

Build time in seconds. Fledge has no dependencies to build; for Rust "clean" builds serde, regex, rayon, csv
and rusqlite too, and the next row starts with them built. A change of one function edits the text of an error
in `parse_ts`. Rust debug builds are incremental (the default); release builds are not (also the default).

<!-- chart: flagship-build unit=" s" title="logscope build time" caption="M3 Ultra, macOS 15.6, 2026-12-18, load ~26, best of 5" -->
![logscope build time](../charts/flagship-build.svg)

| | Fledge | Rust |
|---|---:|---:|
| check only | 🟢 **0.0161** | 🔴 0.176 |
| fast / debug build, clean | 🟢 **0.102** | 🔴 0.811 |
| fast / debug build after a change of one function | 🟢 **0.102** | 🔴 0.455 |
| release build, clean | 🟢 **0.916** | 🔴 9.95 |
| release build, clean, dependencies already built | 🟢 **0.916** | 🔴 5.47 |
| release build after a change of one function | 🟢 **0.36** | 🔴 5.18 |

Size of the program in KB. Both link libsqlite3 dynamically (Fledge Homebrew's, Rust the one of macOS):

<!-- chart: flagship-size unit=" KB" title="logscope binary size" caption="macOS arm64, 2026-12-18" -->
![logscope binary size](../charts/flagship-size.svg)

| | Fledge release | Fledge fast | Rust |
|---|---:|---:|---:|
| as built | 583 | 🟢 **292** | 🔴 2239 |
| stripped | 527 | 🟢 **269** | 🔴 1883 |

Source, without comments and blank lines; tokens of o200k_base (`node bench/tokens.cjs FILE...`).
Rust counts main.rs and Cargo.toml.

<!-- chart: flagship-source unit="" title="logscope source size" caption="o200k_base tokens, lines without comments" -->
![logscope source size](../charts/flagship-source.svg)

| | Fledge | Rust |
|---|---:|---:|
| lines | 🟢 **695** | 🔴 754 |
| tokens | 🟢 **5855** | 🔴 6214 |

## Agent repair without an LLM

[mutations.py](mutations.py) holds 46 mistakes that coding agents make, each written into both versions where the
language has it: wrong types, misspelt names, missing imports, habits from Python, JavaScript, C, Java and Rust
(`x++`, `and`, `!==`, `null`, `.append`, `let mut`, `;`), unhandled errors, a broken regex, off-by-one indexes,
a missing map key, data changed from parallel code, and Rust's borrow and lifetime errors. Seven are mistakes in
one language only: Rust's five ownership errors are correct code in Fledge (values are shared or copied), and
Fledge rejects `.unwrap()` and a name defined twice in one block, which are fine in Rust.

[repair.py](repair.py) injects one at a time into a copy of the program and records (results: [repair.json](repair.json)):

- how it shows: compile error, compiler warning, run-time error, a wrong report on 200,000 test lines, or no effect;
  Rust code that compiles also goes through clippy;
- whether the first message (or the run-time error) names the line of the mistake;
- whether ONE run of a fix tool gives a program that compiles and prints the right report: `fledge fix`; for Rust
  `cargo fix --broken-code`, `cargo clippy --fix --broken-code`, and the suggestions of all compiler errors applied
  the way rustfix applies them, once only the MachineApplicable ones and once also the MaybeIncorrect ones
  (imports, similar names). "Best of four" counts a mistake as fixed if any of the four fixed it;
- the size of what the compiler prints, in tokens: Fledge's JSON from `fledge check logscope.fdg`, Rust's rendered
  messages as `cargo build` shows them (both with relative paths).

The 39 mistakes that both versions have (higher is better):

<!-- chart: flagship-repair unit="" title="Mistakes found and fixed (of 39)" caption="no LLM; one run of each fix tool" higher -->
![Mistakes found and fixed (of 39)](../charts/flagship-repair.svg)

<!-- higher is better -->
| | Fledge | Rust |
|---|---:|---:|
| found by the compiler | 35 | 34 |
| found by the compiler or clippy | 35 | 35 |
| first message points to the right line | 38 | 37 |
| fixed by one `fledge fix` / `cargo fix` | 🟢 **17** | 🔴 9 |
| fixed by one `fledge fix` / best of four Rust tools | 17 | 17 |

Size of the compiler's messages in tokens, for the 33 mistakes that are compile errors in both:

<!-- chart: flagship-error-tokens unit="" title="Compiler messages per mistake, tokens" caption="o200k_base; Fledge JSON vs rendered rustc messages" -->
![Compiler messages per mistake, tokens](../charts/flagship-error-tokens.svg)

| | Fledge | Rust |
|---|---:|---:|
| median | 🟢 **102** | 🔴 145 |
| mean | 🟢 **137** | 🔴 257 |

All 46 mistakes, each in the versions where it is one:

| | Fledge | Rust |
|---|---:|---:|
| found as compile error | 36 of 41 | 38 of 44 |
| found as warning | 1 of 41 | 1 of 44 |
| found as run-time error | 3 of 41 | 4 of 44 |
| found as wrong report | 1 of 41 | 1 of 44 |
| clippy flags a mistake that compiles | – | 2 of 44 |
| first message points to the right line | 40 of 41 | 42 of 44 |
| fixed by one `fledge fix` | 18 of 41 | – |
| fixed by one cargo fix | – | 13 of 44 |
| fixed by one clippy --fix | – | 13 of 44 |
| fixed by MachineApplicable suggestions | – | 14 of 44 |
| fixed by all suggestions | – | 21 of 44 |
| fixed by the best of the four Rust tools | – | 22 of 44 |

<details><summary>Each mistake</summary>

| mistake | kind | Fledge | Rust |
|---|---|---|---|
| str_plus_int | types | compile error, 112 tok, line ✓, fixed | compile error, 82 tok, line ✓, not fixed |
| float_times_int | types | compile error, 113 tok, line ✓, fixed | compile error, 235 tok, line ✓, fixed (any suggestion) |
| narrow_sum | types | compile error, 86 tok, line ✓, not fixed | compile error, 800 tok, line ✓, not fixed |
| optional_as_value | types | compile error, 121 tok, line ✓, not fixed | compile error, 146 tok, line ✓, not fixed |
| swapped_args | types | compile error, 147 tok, line ✓, not fixed | compile error, 221 tok, line ✓, not fixed |
| missing_arg | types | compile error, 77 tok, line ✓, not fixed | compile error, 155 tok, line ✓, not fixed |
| no_return | types | compile error, 93 tok, line ✓, fixed | compile error, 122 tok, line ✗, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| missing_field | types | compile error, 77 tok, line ✓, not fixed | compile error, 71 tok, line ✓, not fixed |
| char_vs_text | types | compile error, 118 tok, line ✓, fixed | compile error, 573 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| field_typo | names | compile error, 101 tok, line ✓, fixed | compile error, 93 tok, line ✓, fixed (any suggestion) |
| fn_typo | names | compile error, 141 tok, line ✓, fixed | compile error, 147 tok, line ✓, fixed (any suggestion) |
| missing_import | names | compile error, 118 tok, line ✓, fixed | compile error, 696 tok, line ✓, not fixed |
| undefined_var | names | compile error, 66 tok, line ✓, not fixed | compile error, 67 tok, line ✓, not fixed |
| method_call | habits | compile error, 107 tok, line ✓, fixed | compile error, 104 tok, line ✓, fixed (any suggestion) |
| len_habit | habits | compile error, 102 tok, line ✓, fixed | compile error, 115 tok, line ✓, fixed (any suggestion) |
| semicolons | habits | compile error, 99 tok, line ✓, fixed | compile error, 62 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| mutability | habits | compile error, 96 tok, line ✓, fixed | compile error, 116 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| null | habits | compile error, 89 tok, line ✓, fixed | compile error, 90 tok, line ✓, not fixed |
| increment | habits | compile error, 65 tok, line ✓, not fixed | compile error, 68 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| python_bool_ops | habits | compile error, 83 tok, line ✓, not fixed | compile error, 233 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| js_strict_eq | habits | compile error, 69 tok, line ✓, not fixed | compile error, 75 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| closure_syntax | habits | compile error, 118 tok, line ✓, fixed | compile error, 124 tok, line ✓, not fixed |
| missing_interpolation | habits | warning, 121 tok, line ✓, fixed | warning, 326 tok, line ✓, clippy ✓, fixed (machine-applicable, any suggestion) |
| append | habits | compile error, 102 tok, line ✓, fixed | compile error, 183 tok, line ✓, fixed (any suggestion) |
| unwrap | habits | compile error, 138 tok, line ✓, fixed | not a mistake here |
| python_parallel | habits | compile error, 83 tok, line ✓, not fixed | compile error, 460 tok, line ✓, not fixed |
| unhandled_error | errors | compile error, 1167 tok, line ✓, not fixed | compile error, 1796 tok, line ✓, not fixed |
| unhandled_error2 | errors | compile error, 221 tok, line ✓, not fixed | compile error, 448 tok, line ✓, not fixed |
| question_mark_misplaced | errors | compile error, 117 tok, line ✓, not fixed | compile error, 142 tok, line ✓, not fixed |
| bad_regex | errors | compile error, 80 tok, line ✓, not fixed | run-time error, line ✓, clippy ✓, not fixed |
| regex_escape | errors | compile error, 131 tok, line ✓, fixed | compile error, 142 tok, line ✓, fixed (any suggestion) |
| last_index | logic | run-time error, line ✓, not fixed | run-time error, line ✓, not fixed |
| percentile_bound | logic | run-time error, line ✓, not fixed | run-time error, line ✓, not fixed |
| missing_key | logic | run-time error, line ✓, not fixed | run-time error, line ✓, not fixed |
| wrong_comparison | logic | wrong report, not fixed | wrong report, not fixed |
| borrow_missing | ownership | not a mistake here | compile error, 176 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| move_out_of_borrow | ownership | not a mistake here | compile error, 137 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| lifetime | ownership | not a mistake here | compile error, 191 tok, line ✓, fixed (any suggestion) |
| string_vs_str | ownership | not a mistake here | compile error, 172 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| mut_self | ownership | not a mistake here | compile error, 493 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| sort_shared | threads | compile error, 92 tok, line ✓, not fixed | compile error, 149 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable) |
| shared_merge | threads | compile error, 125 tok, line ✓, not fixed | compile error, 313 tok, line ✓, not fixed |
| parallel_counter | threads | compile error, 128 tok, line ✓, fixed | compile error, 196 tok, line ✓, not fixed |
| shadowing | fledge rules | compile error, 75 tok, line ✓, not fixed | not a mistake here |
| assign_param | fledge rules | compile error, 83 tok, line ✓, not fixed | compile error, 99 tok, line ✓, fixed (cargo fix, clippy --fix, machine-applicable, any suggestion) |
| untyped_empty | fledge rules | compile error, 73 tok, line ✓, not fixed | compile error, 145 tok, line ✓, not fixed |

</details>

## What this shows, and where Fledge loses

- **Speed.** Fledge release is 1.6x faster than Rust on all cores and about as fast (3%) on one thread. Most of the gap on
  all cores is CPU time Rust spends in std `HashMap` (SipHash) and per-line `String`s for serde: in one run Rust
  used 6.2 s of CPU against Fledge's 2.2 s. A tuned Rust (FxHashMap, borrowed `&str` fields, a faster JSON parser) would close
  much of it; this is the idiomatic version, not the fastest one.
- **Memory: Fledge loses clearly, 2.0 GB against 0.8 GB.** Fledge holds the file and a copy of each line
  (`split` copies; Rust's lines borrow from the file), the CSV rows as strings, and the loop over lines keeps the
  memory of every `json.read` until the chunk ends: a 30-line program that only splits and parses the access log
  peaks 640 MB above one that only splits it. See open problems.
- **Build and size.** Fledge checks in 26 ms and builds an optimised binary in under a second; Rust needs 10 s
  from clean (5.7 s with dependencies built) and 6 s for a release rebuild after a one-line change. Binaries are
  3.8x smaller.
- **Tokens.** Only 6% fewer tokens and 8% fewer lines. Fledge declares one struct field per line and has no
  `#[derive]` or `impl` noise, but it has no `entry().or_default()`, so maps of structs take `if !has(...)` blocks.
- **Repair.** On the 39 shared mistakes both compilers find all but the run-time and logic ones, and point to the
  right line almost always (rustc misses once: a stray `;` gets the return type marked). `fledge fix` alone
  repairs 17, `cargo fix` alone 9; Rust's best of four tools also repairs 17. Rust wins on habits it knows
  (`x++`, `and`/`not`, `!==` are fixed by rustc; Fledge only reports them) and on parameters assigned without
  `mut`. Fledge wins on a missing import (rustc offers no suggestion for a crate's type), `null`, closures from other languages, `str + int`, and the parallel counter.
  Fledge's messages are 30% shorter at the median and half the size on average; rustc's longest ones (a missing
  import, an i32 sum) list many candidates. Every Rust-only mistake (ownership, lifetimes) costs Rust a compile
  round, even though its fixes are good (4 of 5 fixed by cargo fix).
- Neither catches an off-by-one index or a missing map key before running, and neither notices `>` for `>=`.
  A broken regex literal is a compile error in Fledge; in Rust it is a panic at run time, which clippy's
  `invalid_regex` would catch.

## Open problems

- Memory: `json.read` in a loop does not give its memory back per round (about 640 MB here), and `split` of a big
  text copies every line (about 300 MB). Most of the 1.2 GB that Fledge uses more than Rust comes from these two.
- Fixes Fledge could offer and does not: `x++`, `and`/`or`/`not`, `===`/`!==` (rustc fixes them), a missing `?`
  on a `T!` that is then used (`AccessPart! has no fields`), an assignment to a parameter (copy into a `var`),
  a missing struct field (add it with a zero value), `copy(x)` before `sort` in parallel code (the message says
  so), `.par_iter()` (the message names `parallel for` but has no fix), shadowing in one block (rename).
- No scripting-language version (Python, Node.js) of logscope yet, so the interpreter table has Fledge only.
- The HTTP part (`--serve` with the report) was left out to keep the Rust version free of tokio/axum.
