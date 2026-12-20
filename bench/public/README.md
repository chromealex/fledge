# Public benchmark suites

Well-known suites that other languages are measured with, so Fledge's numbers can be checked against programs that
Fledge's authors did not write. Each directory has its source (URL, commit, licence), the other languages' programs
unchanged, the Fledge ports, how they were made, and tables with charts.

**Preliminary.** Single runs can be wrong by 50 to 120 ms, because macOS corrected the time during the
measurements ([why](../README.md#the-clock-of-macos)); the final run uses another clock. This concerns clbg, plb2, kostya, hanabi and awfy.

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

Compiled languages and interpreters are in separate tables. Best of 5 (runs over 30 s once; from the next measurement on, runs over 3 s three times), with the load average
next to each table; marks as in bench/marks.py (3% tolerance). How far to trust the numbers:

- clbg and techempower took the machine-wide benchmark slot (`measure_all.sh`), so no other benchmark, build or test
  of this project ran. The machine was still not idle: other programs kept the load average at 8-17 (28 cores), and
  it was falling from 76 when techempower started.
- plb2, kostya, hanabi and awfy were **measured under load** (load average up to 89), and are to be measured again on
  an idle machine. Small differences in them mean nothing.
- The Ruby numbers of plb2, kostya, hanabi and awfy are too slow: that Ruby was an x86-64 program under Rosetta. They will
  be measured again with an ARM64 one; `measure` now stops when a language is not an ARM64 program on an ARM64 Mac.
- `measure` compares the output of every run with the reference program's, and drops a column whose output differs.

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

| suite | table | wins | ties | losses | biggest losses |
|---|---|---:|---:|---:|---|
| [Benchmarks Game](clbg/README.md) | compiled, time | 0 | 1 | 9 | nbody (1.9 vs Rust 1.35); fannkuchredux (1.54 vs Rust 0.805); spectralnorm (0.084 vs Rust 0.0503) ... |
| [Benchmarks Game](clbg/README.md) | compiled, memory | 1 | 2 | 7 | fannkuchredux (2.5 vs Swift 1.5); spectralnorm (4.6 vs C++ 1.6); binarytrees (9.96e+03 vs C 136) ... |
| [plb2](plb2/README.md) | compiled, time | 0 | 0 | 4 | nqueen (2.19 vs Rust 2.11); matmul (0.573 vs Rust 0.496); sudoku (2.41 vs C 1.7) ... |
| [plb2](plb2/README.md) | compiled, memory | 0 | 1 | 3 | matmul (54.9 vs C 52.8); sudoku (1.3 vs C 1.2); bedcov (427 vs C 62.3) |
| [plb2](plb2/README.md) | interpreters, time | 0 | 0 | 4 | nqueen (73.8 vs Bun 3.82); matmul (26.1 vs LuaJIT 2.43); sudoku (26.4 vs Bun 3) ... |
| [plb2](plb2/README.md) | interpreters, memory | 1 | 0 | 3 | nqueen (5 vs LuaJIT 1.7); sudoku (5.1 vs LuaJIT 3.1); bedcov (1.06e+03 vs Node.js 314) |
| [kostya/benchmarks](kostya/README.md) | compiled, time | 1 | 1 | 1 | bf-mandel (9.8 vs C# 8.54) |
| [kostya/benchmarks](kostya/README.md) | compiled, memory | 0 | 0 | 3 | bf-bench (1.3 vs C 1.2); bf-mandel (1.7 vs C 1.5); primes (126 vs C++ 70.2) |
| [kostya/benchmarks](kostya/README.md) | interpreters, time | 0 | 0 | 3 | bf-bench (21.5 vs Bun 2.44); bf-mandel (226 vs Node.js 28.7); primes (0.445 vs Bun 0.269) |
| [kostya/benchmarks](kostya/README.md) | interpreters, memory | 2 | 1 | 0 |  |
| [hanabi1224 PLB](hanabi/README.md) | compiled, time | 1 | 1 | 2 | lru (0.126 vs Rust 0.0949); coro-prime-sieve (31.9 vs Go 0.0503) |
| [hanabi1224 PLB](hanabi/README.md) | compiled, memory | 0 | 0 | 4 | nsieve (40.3 vs C++ 6.1); merkletrees (50.2 vs Rust 32); lru (37.9 vs Rust 1.5) ... |
| [hanabi1224 PLB](hanabi/README.md) | interpreters, time | 1 | 0 | 3 | merkletrees (0.73 vs Bun 0.0689); lru (0.275 vs PyPy 0.159); coro-prime-sieve (35.9 vs Bun 0.0737) |
| [hanabi1224 PLB](hanabi/README.md) | interpreters, memory | 2 | 0 | 2 | merkletrees (398 vs Ruby 40.2); coro-prime-sieve (147 vs Ruby 30.2) |
| [Are We Fast Yet](awfy/README.md) | compiled, time | 2 | 1 | 11 | Richards (0.9 vs Java 0.55); CD (0.604 vs C++ 0.3); Havlak (0.828 vs Java 0.507) ... |
| [Are We Fast Yet](awfy/README.md) | compiled, memory | 4 | 0 | 10 | DeltaBlue (258 vs C++ 22.1); Richards (2.18e+03 vs C++ 1.7); Json (428 vs C++ 4.1) ... |
| [Are We Fast Yet](awfy/README.md) | interpreters, time | 0 | 0 | 14 | DeltaBlue (0.675 vs Bun 0.0589); Richards (3.68 vs Bun 0.0931); Json (0.409 vs Bun 0.05) ... |
| [Are We Fast Yet](awfy/README.md) | interpreters, memory | 0 | 0 | 14 | DeltaBlue (35.3 vs Python 28.8); Richards (224 vs Lua 2.1); Json (49.4 vs LuaJIT 6.3) ... |
| [TechEmpower test types](techempower/README.md) | requests/s | 2 | 0 | 4 | db (58,232 vs 92,842 req/s); queries (4,409 vs 7,130 req/s); fortunes (58,606 vs 82,810 req/s) ... |

<!-- /summary -->

Tokens (MultiPL-E, Rosetta Code): see those READMEs; Fledge needs fewer tokens than Rust, Go and C for the Rosetta
tasks, more than Python everywhere, and more than Rust and TypeScript for the MultiPL-E completions.

## Toolchains

Installed with Homebrew for this work: go. Used as found: Apple clang 17, rustc 1.99, OpenJDK 27, .NET 10,
Swift 6.2, Zig 0.17, Node 22, Bun, Deno, CPython 3.10, PyPy 3, PHP 8.6, Ruby 3.4, Lua 5.5, LuaJIT 2.1,
PostgreSQL 17, wrk, GMP, PCRE2, APR, Boost, libomp. npm package gpt-tokenizer in a scratch folder (token counts).
