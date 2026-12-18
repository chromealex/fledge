# Public benchmark suites

Well-known suites that other languages are measured with, so Fledge's numbers can be checked against programs that
Fledge's authors did not write. Each directory has its source (URL, commit, licence), the other languages' programs
unchanged, the Fledge ports, how they were made, and tables with charts.

| suite | what | Fledge ports |
|---|---|---|
| [clbg](clbg/README.md) | Computer Language Benchmarks Game: 10 tasks, official sizes and outputs, the fastest published C, C++, Rust, Go, Java, C#, Swift programs and the scripting languages | 10 |
| [plb2](plb2/README.md) | attractivechaos/plb2: nqueen, matmul, sudoku, bedcov | 4 |
| [kostya](kostya/README.md) | kostya/benchmarks: brainfuck (bench.b, mandel.b), primes | 2 |
| [hanabi](hanabi/README.md) | hanabi1224 Programming-Language-Benchmarks: nsieve, merkletrees, lru, coro-prime-sieve | 4 |
| [awfy](awfy/README.md) | Are We Fast Yet: 14 benchmarks under its porting rules, mainly for the interpreter | 14 + SOM library |
| [techempower](techempower/README.md) | TechEmpower test types run locally (json, plaintext, db, queries, fortunes, updates) | 1 server |
| [multipl-e](multipl-e/README.md) | MultiPL-E HumanEval: a Fledge translator, pass@1 and tokens, Fledge vs Python, Rust, TypeScript | translator |
| [rosetta](rosetta/README.md) | Rosetta Code: tokens of 12 tasks against every solution on each page | 12 |

Compiled languages and interpreters are in separate tables. Every suite is measured alone on the machine
(`measure_all.sh`, through the shared benchmark slot), best of 5 (runs over 30 s once), with the system load next
to each table; marks as in bench/marks.py (3% tolerance).

## Tests

Every Fledge port is also a test: `bench/public/tests.txt` lists each with a small input and its expected output
(the suite's official output where there is one), and `tests/public.sh` (part of `tests/run.sh`) runs it in all
four modes: `fledge run`, `run --interpret`, `build`, `build --release`. The same list is the seed set for
differential fuzzing. Two bugs found this way are fixed with regression tests: the interpreter freed a struct a
function returned (tests/ok/value_return_region.fdg), and the postgres module let http handler threads share one
connection (tests/data/postgres_test.fdg, "threads share a db").

## Wins, ties and losses

Against the best other language of each row (Fledge release build in compiled tables, the Fledge interpreter in
interpreter tables). Every loss is listed in QUEUE.md as a final-tuning input.

<!-- summary -->

Not measured yet.

<!-- /summary -->

Tokens (MultiPL-E, Rosetta Code): see those READMEs; Fledge needs fewer tokens than Rust, Go and C for the Rosetta
tasks, more than Python everywhere, and more than Rust and TypeScript for the MultiPL-E completions.

## Toolchains

Installed with Homebrew for this work: go. Used as found: Apple clang 17, rustc 1.99, OpenJDK 27, .NET 10,
Swift 6.2, Zig 0.17, Node 22, Bun, Deno, CPython 3.10, PyPy 3, PHP 8.6, Ruby 3.4, Lua 5.5, LuaJIT 2.1,
PostgreSQL 17, wrk, GMP, PCRE2, APR, Boost, libomp. npm package gpt-tokenizer in a scratch folder (token counts).
