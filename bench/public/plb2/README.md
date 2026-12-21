# plb2

[Programming Language Benchmark v2](https://github.com/attractivechaos/plb2) by Attractive Chaos: four CPU-bound
tasks where every language implements the same algorithm, single-threaded, without library help: nqueen (15 queens,
bit masks), matmul (two 1500 x 1500 matrices), sudoku (4000 hard puzzles, the kudoku algorithm) and bedcov (overlaps
of two sets of 1,000,000 intervals with an implicit interval tree).

## Source

- https://github.com/attractivechaos/plb2, commit `1181b3b83fea52ee85a66548845f8bf92e33fb67` (2025-01-30), cloned
  to `upstream/` (not in git). The programs of the suite are copied unchanged to `programs/`.
- Licence: CC0 1.0 for the repository (`LICENSE` here); the C and some other files also carry an MIT header by
  Attractive Chaos, kept as they are.

## Columns and builds

Compiled: Fledge release (`fledge build --release --native`), Fledge fast (`fledge build`), and the suite's C, Rust,
Go, Java, C# and Swift programs, built as the suite's Makefiles say: `clang -O3 -fwrapv -flto`, `rustc -C opt-level=3`,
`go build` (Go 1.27), `javac` + `java` (OpenJDK 27), `swiftc -Ounchecked` (Swift 6.2). C#: the suite's .csproj asks for
.NET 8 with native AOT; here .NET 10 with the JIT (`dotnet build -c Release`), to avoid downloading the AOT toolchain.
Zig is used when a `zig` compiler is installed (nqueen and matmul only). The suite has no C++.

Interpreters: Fledge interp (`fledge run --interpret`), Fledge run (the JIT, as a reference), Node.js and Bun (the
same JavaScript file), Python 3.10 and PyPy 3 (the same Python file), PHP 8.6 with the tracing JIT (nqueen and matmul
only), Ruby with YJIT, Lua 5.5 and LuaJIT (bedcov needs LuaJIT's `bit` library).

Every program runs with no arguments, at the suite's sizes, because not all of them read a size from the command line.
Runs over 30 s are measured once, from the next measurement on runs over 3 s three times. Outputs are compared before timing (`bench.py verify`); the matmul result is compared
to 6 decimals, as the programs print different digits. Left out: the suite's Rust bedcov, which prints 8195479573
where C and all others print 8195494005.

## The Fledge ports

`fdg/*.fdg`, the same steps as the suite's C programs:

- nqueen: arrays for the masks, `<<`, `>>`, `&`, `|` on int.
- matmul: rows as `[f64]` arrays. The i-k-j loop works on two rows at a time. Both use the same
  `b[k][j]`. Each cell still gets one product for every k, in the same order. An odd last row runs alone.
  The result is printed to six decimal places.
- sudoku: the sparse matrix as `[u16]` arrays and integer counters. Each step records the newly forbidden
  rows in visit order. Backtracking restores their counts. One `print` per solution.
- bedcov: four integer arrays hold starts, ends, subtree maxima and input indexes. Two stable radix passes sort
  the 28-bit starts. The implicit interval tree uses a stack of pending parents and a reusable list of hit
  indexes in the spare maximum array of the query set. A sorted leaf block can skip
  individual start checks when its last start precedes the query end. A second pass
  merges the sorted hits and clips the outer bounds. Coverage uses a 64-bit total.

`tests/public.sh` runs the ports at small sizes in all four Fledge modes against the C programs' output
(`expected/`).

## Results

The [December 21 run with larger blocks](bedcov-vm-all-21dec.jsonl) used `9aca684c`.
The compiler reports its base revision `fee37830`. The traversal skips empty prefixes
by subtree maximum and checks the start bound once per full group of 16 intervals.
The generator visits the odd and even states of splitmix32 in separate passes.
It produces the same starts and lengths and advances by two states per interval.
Queries, hits and the second pass stay in the same order.

The [December 21 block traversal run](bedcov-block-all-21dec.jsonl) used Fledge `135c8b7a`.
The [previous traversal](bedcov-all-21dec.jsonl) used Fledge `16dec562`.
All 15 programs processed two sets of one million intervals under load. Each answer matched C.
Run `python3 bench/public/plb2/bench.py measure --interleave 4 bedcov` to repeat the comparison.

The [December 21 Sudoku run](sudoku-all-21dec.jsonl) covers all 4,000 puzzles with the new undo log.
Both groups used up to four interleaved rounds. The machine was busy. The log includes elapsed time,
user plus system CPU time and peak memory for every launch. The sources are at `03ab0c37`.
The binary was built before that commit and reports `73c00a96e2`. This run used Node.js 26
and native ARM64 Ruby 4.0 with YJIT. Earlier Ruby runs under Rosetta are omitted from the tables.
Run `python3 bench/public/plb2/bench.py measure --interleave 4 sudoku` to repeat it.

The earlier December 21 compiler run used the new matmul port and unchanged sudoku at `5167f77c`.
The binary was built before the commits and reports `2c06d1e488`. The logs for [matmul](matmul-cpu-21dec.jsonl)
and [sudoku](sudoku-cpu-21dec.jsonl) cover four interleaved rounds per program with other
applications running. Each line includes user plus system CPU time in microseconds.
Run `python3 bench/public/plb2/bench.py measure --compiled-only --interleave 4 matmul sudoku`
to repeat this comparison. The matmul interpreter results still use the earlier port.
The installed Zig compiler rejected the unmodified
matmul source because a local variable is never mutated. There is no Zig timing.

The December 20 compiler run used the same nqueen source and the same default size of 15.
Fledge release can now turn the inner loop into a bit scan. The timer used CLOCK_UPTIME_RAW.
The original Zig program did not build with the installed Zig version and has no timing.

Use `python3 bench/public/plb2/bench.py measure 5 --compiled-only nqueen` to repeat the compiler comparison.
The interpreter results keep their original date, processor and load. Run `bench.py tables` afterwards.

<!-- results -->

**Measured under load.** Other jobs ran on this machine. See the last table for load averages. Repeat on an idle machine. Runs on December 18 may be off by 50 to 120 ms. See [the clock of macOS](../../README.md#the-clock-of-macos).

### compiled: run time, seconds

<!-- chart: public-plb2-compiled-time unit=" s" title="plb2, compiled: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-20 to 2026-12-21, load 6-58, best of 3–5, measured under load" -->
![plb2, compiled: run time, seconds](../../charts/public-plb2-compiled-time.svg)

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nqueen 15 | 🟢 **1.44** | 🔴 2.51 | 2.19 | 2.18 | 2.39 | 2.41 | 2.38 | 🔴 2.45 |
| matmul 1500 | 🟢 **0.43** | 0.972 | 0.497 | 0.493 | 0.992 | 1.83 | 🔴 2.3 | 0.499 |
| sudoku 200 x 20 | 🟢 **1.31** | 1.82 | 1.75 | 1.88 | 2.47 | 2.86 | 🔴 3.65 | 2.11 |
| bedcov 1,000,000 | 🟢 **0.45** | 0.491 | 0.667 | – | 0.803 | 🔴 1.71 | 1.26 | 1.05 |

### compiled: peak memory, MB

<!-- chart: public-plb2-compiled-memory unit=" MB" title="plb2, compiled: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-20 to 2026-12-21, load 6-58, best of 3–5, measured under load" -->
![plb2, compiled: peak memory, MB](../../charts/public-plb2-compiled-memory.svg)

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nqueen 15 | 1.3 | 1.3 | 🟢 **1.2** | 1.4 | 3.9 | 🔴 36.1 | 🔴 35.7 | 1.5 |
| matmul 1500 | 54.90625 | 54.921875 | 🟢 **52.78125** | 54.484375 | 56.9375 | 🔴 122 | 87.671875 | 🟢 **53.03125** |
| sudoku 200 x 20 | 1.375 | 1.34375 | 🟢 **1.15625** | 1.328125 | 4.640625 | 🔴 71.59375 | 46.265625 | 3.1875 |
| bedcov 1,000,000 | 🟢 **35.78125** | 🟢 **35.875** | 62.296875 | – | 66.734375 | 🔴 834.21875 | 105.109375 | 78.4375 |

### interpreters: run time, seconds

<!-- chart: public-plb2-interp-time unit=" s" title="plb2, interpreters: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-21, load 6-90, best of 1–5, measured under load" -->
![plb2, interpreters: run time, seconds](../../charts/public-plb2-interp-time.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | PHP | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nqueen 15 | 73.8 | 🟢 **2.57** | 4.83 | 3.82 | 🔴 318 | 7.76 | 5.24 | – | – | 4.55 |
| matmul 1500 | 26.1 | 🟢 **2.25** | 3.1 | 3.14 | 🔴 281 | 4.99 | – | – | 62.9 | 2.43 |
| sudoku 200 x 20 | 24.1 | 🟢 **1.85** | 4.54 | 3.44 | 🔴 111 | 10.6 | – | 56.2 | 67.7 | 5.98 |
| bedcov 1,000,000 | 2.09 | 🟢 **0.508** | 2 | 1.84 | 🔴 53.2 | 5.23 | – | 6.42 | – | 10.2 |

### interpreters: peak memory, MB

<!-- chart: public-plb2-interp-memory unit=" MB" title="plb2, interpreters: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-21, load 6-90, best of 1–5, measured under load" -->
![plb2, interpreters: peak memory, MB](../../charts/public-plb2-interp-memory.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | PHP | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nqueen 15 | 5 | 6.5 | 36.1 | 26.2 | 9.3 | 🔴 38.7 | 26.5 | – | – | 🟢 **1.7** |
| matmul 1500 | 🟢 **58.8** | 61.3 | 94.2 | 82.7 | 🔴 271.6 | 92.3 | – | – | 85.4 | 72.4 |
| sudoku 200 x 20 | 7.265625 | 9.765625 | 59.265625 | 39.46875 | 11.328125 | 🔴 69.46875 | – | 18.875 | 5.203125 | 🟢 **3.09375** |
| bedcov 1,000,000 | 🟢 **41.5625** | 44.265625 | 371.9375 | 324.890625 | 478.390625 | 455.1875 | – | 337.953125 | – | 🔴 575.84375 |

### System load during the runs

| task | started | load before | load after |
|---|---|---:|---:|
| nqueen compiled | 2026-12-20 19:29 | 🔴 33.4 | 🟢 **18.1** |
| nqueen interp | 2026-12-18 14:22 | 🟢 **17.5** | 🔴 52.8 |
| matmul compiled | 2026-12-21 03:19 | 12.2 | 12.3 |
| matmul interp | 2026-12-18 14:55 | 🟢 **25.2** | 🔴 89.6 |
| sudoku compiled | 2026-12-21 07:23 | 🔴 58.4 | 🟢 **48.5** |
| sudoku interp | 2026-12-21 07:23 | 🔴 58.4 | 🟢 **48.5** |
| bedcov compiled | 2026-12-21 12:00 | 🔴 8.1 | 🟢 **6.5** |
| bedcov interp | 2026-12-21 12:00 | 🔴 8.1 | 🟢 **6.5** |

<!-- /results -->
