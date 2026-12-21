# Public benchmark suites

Well-known suites that other languages are measured with, so Fledge's numbers can be checked against programs that
Fledge's authors did not write. Each directory has its source (URL, commit, licence), the other languages' programs
unchanged, the Fledge ports, how they were made, and tables with charts.

The charts show the input for each task. Hover over a point to see the date of the run.
Compilers and interpreters may use different inputs. Compare programs within the same group.
For older measurements the input labels come from the published tables.
Where individual launches are linked, peak memory uses the lowest RSS in KiB divided by 1024.
The 3% tie check runs before display rounding. Older results without logs keep their original precision.

**Preliminary.** Single runs can be wrong by 50 to 120 ms, because macOS corrected the time during the
measurements ([why](../README.md#the-clock-of-macos)); the final run uses another clock. This affects the December 18 results in
clbg, plb2, kostya and hanabi. All 14 Are We Fast Yet tasks have since been timed with the steady clock.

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
- The December 18 Ruby runs used Rosetta. Hanabi LRU was measured again on December 20 with ARM64 Ruby and a steady clock.
  The Hanabi tables omit the remaining translated runs. The website omits translated Ruby runs in every suite.
- `measure` compares the output of every run with the reference program's, and drops a column whose output differs.

For the suites using `common.py`, use `measure --interleave` to spread each program's runs
across the measurement window. Each round visits every remaining program once. The second round
of each pair reverses the order. The next pair starts one position later. The same time limits
and output checks apply. Set `BENCH_PUBLIC_SAMPLES` to a new file to preserve the order and load.
New logs also record process CPU time in microseconds. The launcher adds user and system time
from the same process as the elapsed time and peak memory sample. The site shows the median
CPU time across all successful repetitions in milliseconds. The CPU chart uses the lowest
median for each language. Open the repeat table to see each implementation. Older logs have
no CPU samples.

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
| [plb2](plb2/README.md) | compiled, time | 4 | 0 | 0 |  |
| [plb2](plb2/README.md) | compiled, memory | 1 | 0 | 3 | nqueen (1.3 vs C 1.2); matmul (54.9 vs C 52.8); sudoku (1.38 vs C 1.16) |
| [plb2](plb2/README.md) | interpreters, time | 0 | 0 | 4 | nqueen (73.8 vs Bun 3.82); matmul (26.1 vs LuaJIT 2.43); sudoku (24.1 vs Bun 3.44) ... |
| [plb2](plb2/README.md) | interpreters, memory | 2 | 0 | 2 | nqueen (5 vs LuaJIT 1.7); sudoku (7.27 vs LuaJIT 3.09) |
| [kostya/benchmarks](kostya/README.md) | compiled, time | 0 | 1 | 2 | bf-bench (1.5 vs Rust 1.35); bf-mandel (9.8 vs C# 8.54) |
| [kostya/benchmarks](kostya/README.md) | compiled, memory | 0 | 0 | 3 | bf-bench (1.33 vs C 1.19); bf-mandel (1.7 vs C 1.5); primes (100 vs C++ 71) |
| [kostya/benchmarks](kostya/README.md) | interpreters, time | 0 | 0 | 3 | bf-bench (21.5 vs Bun 2.44); bf-mandel (226 vs Node.js 28.7); primes (0.445 vs Bun 0.269) |
| [kostya/benchmarks](kostya/README.md) | interpreters, memory | 2 | 1 | 0 |  |
| [hanabi1224 PLB](hanabi/README.md) | compiled, time | 3 | 0 | 1 | coro-prime-sieve (31.9 vs Go 0.0503) |
| [hanabi1224 PLB](hanabi/README.md) | compiled, memory | 1 | 0 | 3 | nsieve (40.4 vs C++ 6.12); merkletrees (50.2 vs Rust 32); coro-prime-sieve (39.8 vs Rust 3.3) |
| [hanabi1224 PLB](hanabi/README.md) | interpreters, time | 1 | 0 | 3 | merkletrees (0.73 vs Bun 0.0689); lru (0.282 vs PyPy 0.0848); coro-prime-sieve (35.9 vs Bun 0.0737) |
| [hanabi1224 PLB](hanabi/README.md) | interpreters, memory | 1 | 1 | 2 | merkletrees (398 vs PHP 42.4); coro-prime-sieve (147 vs Bun 35.6) |
| [Are We Fast Yet](awfy/README.md) | compiled, time | 7 | 3 | 4 | Bounce (0.0994 vs C++ 0.0884); List (0.179 vs C++ 0.168); NBody (0.0721 vs C++ 0.0595) ... |
| [Are We Fast Yet](awfy/README.md) | compiled, memory | 7 | 3 | 4 | DeltaBlue (44.5 vs C++ 25.9); Havlak (398 vs C++ 38.1); Sieve (1.77 vs C++ 1.25) ... |
| [Are We Fast Yet](awfy/README.md) | interpreters, time | 1 | 0 | 13 | DeltaBlue (0.393 vs Bun 0.0681); Richards (1.82 vs Bun 0.0971); Json (0.401 vs Bun 0.0508) ... |
| [Are We Fast Yet](awfy/README.md) | interpreters, memory | 0 | 0 | 14 | DeltaBlue (37.2 vs Ruby 27.5); Richards (7.56 vs Lua 2.08); Json (8.9 vs LuaJIT 6) ... |
| [TechEmpower test types](techempower/README.md) | requests/s | 2 | 0 | 4 | db (58,232 vs 92,842 req/s); queries (4,409 vs 7,130 req/s); fortunes (58,606 vs 82,810 req/s) ... |

<!-- /summary -->

Tokens (MultiPL-E, Rosetta Code): see those READMEs; Fledge needs fewer tokens than Rust, Go and C for the Rosetta
tasks, more than Python everywhere, and fewer than Rust and TypeScript (a tie) for the MultiPL-E completions.

## Toolchains

Installed with Homebrew for this work: go. Used as found: Apple clang 17, rustc 1.99, OpenJDK 27, .NET 10,
Swift 6.2, Zig 0.17, Node 22, Bun, Deno, CPython 3.10, PyPy 3, PHP 8.6, Ruby 3.4, Lua 5.5, LuaJIT 2.1,
PostgreSQL 17, wrk, GMP, PCRE2, APR, Boost, libomp. npm package gpt-tokenizer in a scratch folder (token counts).
