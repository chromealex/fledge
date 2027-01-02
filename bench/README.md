# Fledge benchmarks

All measurements of Fledge, with the programs, the method and the rows that Fledge loses.

- [All tables](#all-tables): what is measured where
- [Summary charts](#summary-charts): how the two charts of the main README are made
- [How good the numbers are now](#how-good-the-numbers-are-now)
- [Measuring again](#measuring-again)
- The tables on this page: [ten programs](#ten-programs), [threads](#threads), [Fledge vs Zero](#fledge-vs-zero),
  [shaders](#shaders), [Fledge as a scripting language](#fledge-as-a-scripting-language)

## All tables

| folder | what is in it |
|---|---|
| this page | ten small programs against C, C++, Rust, C#, Java, Kotlin, Go, Swift, Zig and scripting languages; build times of a larger program |
| [LOSSES.md](LOSSES.md) | every row of every table where Fledge is not first |
| [modules](modules/README.md) | every standard module against C, Rust and others, and the interpreters |
| [parallel](parallel/README.md) | multithreaded programs in compiled and scripting languages at 1 to 28 threads |
| [public](public/README.md) | public benchmark suites: Benchmarks Game, TechEmpower, MultiPL-E, Rosetta Code and others |
| [shaders](shaders/README.md) | GPU shaders in Fledge against MSL, WGSL, GLSL, HLSL, Slang and rust-gpu |
| [shaders/real](shaders/real/README.md) | fourteen shaders of well-known open projects |
| [flagship](flagship/README.md) | logscope, a full program in Fledge and Rust, and how many mistakes the tools repair |
| [threads](threads/README.md) | parallel loops, spawn, channels |
| [jobs](jobs/README.md) | shared memory and graphs of jobs |
| [embed](embed/README.md) | Fledge inside a C program against Lua and LuaJIT |
| [generics](generics/README.md) | generic code against hand-written code |
| [fixed](fixed/README.md) | Q32.32 arithmetic with saturation in Fledge, C and Rust |
| [f32](f32/README.md) | f32 against f64 |
| [runtime](runtime/README.md) | start of a program and the allocator on 1 to 28 threads, against C, Rust and Go |
| [scale](scale/README.md) | the compiler and the language server on very large programs |
| [windows](windows/README.md) | Fledge 1.0 on Windows: the programs, threads, jobs, public suites, modules and logscope in tables of their own |
| [rattle](rattle/README.md) | source size and mistakes found, against Rust checked by Rattle |

## Fixed-point feedback

Each program runs a chain of ten million updates on one thread. Each product and sum saturates
at the signed 64-bit limits. The charts show the median of eight runs after a warm-up.
See the [sources, checks and tables](fixed/README.md).

![Q32.32 elapsed time](charts/fixed-elapsed.svg)

![Q32.32 CPU time](charts/fixed-cpu.svg)

## Summary charts

The main README shows two groups, compilers and interpreters, each with one chart for CPU, memory and tokens, and for the
compilers the GPU.

- **Tests.** Every program that the languages of a group have in the same form: the ten programs of this page (and
  `hello`, the start-up, for the interpreters) and the seven parallel programs of [parallel](parallel/README.md), with
  28 threads. They stand on the x axis, each group from Fledge's fastest program to its slowest, in the same order in all charts of
  a group. The GPU chart has shaders instead: the five of [shaders](shaders/README.md), and those of
  [shaders/real](shaders/real/README.md) at their larger size as far as they are measured.
- **Values.** The measured time, memory or number of tokens, on a logarithmic scale; nothing is scaled to Fledge. Time is
  the time from start to end of the process, so start-up counts, and for interpreters and JITs compiling too. Tokens are
  counted with o200k_base, without comments. A language that has no such program, or no valid measurement, has
  no point there and its line has a gap.
- **Average.** The number beside each language is the geometric mean of its value divided by Fledge's, over the
  tests that both have; the number of these tests is in brackets. Two values within 3% count as equal.
  Two languages with different numbers of tests are compared on different programs: look at the lines too.
- **Languages.** The README shows each language in its usual mode, and also in its fastest other mode (another engine,
  other build options) if that one beats the usual mode by more than 3% on average over the tests both have. C# AOT is
  1.7% faster than C# with its JIT, which counts as equal, so it is not shown; Deno is slower than Bun. Fledge is shown with `run` and
  `run --interpret` beside the interpreters. summary.json has the other modes too. Assembly and Zero have only some of
  the programs and are not in the README's charts. A line ends where a language has no parallel programs.
- **How the two groups of programs were measured** differs: 5 runs against 3, and another load of the machine. The charts say so below,
  and the parallel programs of Fledge, C and C++ are built for the processor of this machine (`--native`, `-mcpu=native`),
  those of Zig with ReleaseFast, without checks, so they count for "Zig fast". In the charts no line is drawn from one group to the other.

Not in the summary:

<!-- left out -->
- bench/modules: most languages use a library there, often written in C, and few tests have every language.
- Benchmarks Game variants in bench/parallel: the published programs use other algorithms and hand tuning than the Fledge ports, and some languages have none.
- http of bench/parallel: measured in requests per second, not in time.
- bench/flagship, bench/big, bench/generics, bench/f32, bench/threads, bench/jobs: only Rust, C or C++ to compare with, or another unit; bench/big has build times.
- bench/shaders/real: its ports were corrected on 19 December 2026 and their GPU times are to be measured again.
- peak memory of Python and PHP in the parallel programs: they start processes, and only the first one was measured.
<!-- /left out -->

### Public suites on the website

[Public suites](https://chromealex.github.io/fledge/bench/#public) compares five [external suites](public/README.md).
Each chart uses one suite and one input class. The compiled baseline is Fledge release. The interpreter baseline
is Fledge interp. A win means the baseline beats every measured non-Fledge language outside the 3% tie band.
Missing results do not count. The charts omit Ruby runs translated by Rosetta. Where a language has more than
one program, its fastest program supplies both time and memory.

### bench/summary.json

`python3 bench/charts.py` writes the numbers behind the charts into [summary.json](summary.json):

| field | meaning |
|---|---|
| `groups[]` | `compilers` and `interpreters`: `id`, `name`, `baseline` (the language with average 1) |
| `public[]` | one group per external suite and input class, with its own tests and a win, tie and loss count for each metric |
| `groups[].old`, `old_tests` | a note on tests where Fledge's numbers are out of date and are being measured again, and those tests; missing without any |
| `groups[].languages[]` | `id`, `name`, `mode`; `usual`: the usual mode of its language; `readme`: shown in the README |
| `groups[].suites[]` | the groups of tests along the x axis: `id`, `name`, `measured` (machine, date, load, runs), `tests` |
| `groups[].metrics` | `cpu` (s), `gpu` (ms), `memory` (MB), `tokens`; without `gpu`, the group has `no_gpu`, the reason |
| `metrics.*.tests`, `series` | ids of the tests in x order; for each language one value per test, `null` where there is none |
| `metrics.*.average` | per language: `ratio` (the geometric mean, above 1 = more than Fledge) and `tests`, how many it covers |
| `metrics.cpu.same_tests`, `metrics.memory.same_tests` | a sentence comparing two modes of one language over the same tests, where one has fewer; or empty |
| `metrics.*.unit`, `scale`, `better`, `title`, `axis`, `notes`, `source` | texts for the chart; the files the values come from |
| `metrics.gpu.languages`, `suites` | the GPU has its own languages and suites, in place of the group's |
| `tests` | per test: `name`, `what` it does, `source` (the Fledge program) |
| `left_out[]` | `what` is not in the summary and `why` |
| `tolerance` | values closer than this count as equal (bench/marks.py) |

## How good the numbers are now

**1.0 itself was measured on Windows** on 1 January 2027: [windows](windows/README.md), on another processor, so not to be compared
with the tables here.

**The numbers on this page are preliminary**: they were measured from 18 to 24 December 2026, most of them on 18 December, with builds of
Fledge before 1.0 and with clang 17.0.0, while other programs were running. Changes since then, also in 1.0, are not in them. A full
run on a quiet machine is planned after 1.0.

### The clock of macOS

On macOS `CLOCK_MONOTONIC` jumps when the system corrects the time over the network. On 19 December 2026 the log of this Mac
has 12 such corrections between 11:24 and 20:08, of 51 to 123 ms and in both directions; a program that read the clock without a
pause saw it go back by 89 ms at one of them. The small C programs that time the following tables used that clock, so **a single run
there can be wrong by 50 to 120 ms**, too long or too short:

- the [ten programs](#ten-programs) and the [scripting tables](#fledge-as-a-scripting-language) on this page, and the averages made from them
- [public](public/README.md) runs from 18 December in clbg, plb2, kostya and hanabi
- [Fledge vs Zero](#fledge-vs-zero) and [embed](embed/README.md)

A median of several runs hardly moves by one such run; a table with the best of several runs can show one that is too short. Which
values are affected can't be told afterwards. The final run uses `CLOCK_UPTIME_RAW`, which does not follow corrections. The other
tables are timed in Python with `perf_counter`, which does not either; memory, energy and tokens don't depend on a clock.

## Measuring again

To get the same tables on your machine: `bench/reproduce.sh` (tool versions, machine info, variance and the
colour marks are explained in [REPRODUCE.md](REPRODUCE.md)).

Before a release `bench/final.sh COMMIT` measures all of them on that commit and a quiet machine, goes on where it was
interrupted, and puts the numbers into the tables, the charts and README.md (`bench/final.sh --help`).

```
python3 bench/run.py 5 --min --save          # the ten programs: bench/programs.json
python3 bench/run.py 5 --scripting --save    # the same, run from source
python3 bench/parallel/bench.py measure psum --table compiled    # one parallel program: bench/parallel/results
node bench/tokens.cjs --save                 # source sizes: bench/tokens.json
python3 bench/charts.py                      # summary.json, the summary charts, the README, the tables of the ten programs
python3 bench/losses.py > bench/LOSSES.md    # the rows that Fledge loses
```

`bench/charts.py` without arguments measures nothing: after any change of the numbers above run it, and commit what it
writes; `tests/bench.sh` checks that. Tables that other scripts print (their READMEs say how) are pasted into the README of their folder;
then `python3 bench/marks.py FILE && python3 bench/charts.py FILE` marks them and draws their charts. No
script writes tables into the main README.

## Ten programs

Ten small programs, each written as usual in its language with the standard library: five that only compute, and five that count words, build trees, sort records, take text apart and filter numbers.
`python3 bench/run.py` prints run time, peak memory, size of the program and build time, and checks that all versions print the same answer. It takes medians of 7 runs, builds everything with -O3 (or with `--native` for this machine in every language), and shows the faster of clang and gcc for C.

Where the comparison is not like for like:

- Only Fledge checks for int overflow here; Rust does so only in debug builds.
- Fledge may use several cores (sort, pipeline); the others do as they are written. The column with one thread shows Fledge without that.
- fib: Fledge puts small recursive functions into themselves a few times. Then the C compiler sees equal calls and computes them once, so this measures the optimiser more than the cost of a call.
- matrix multiply, n-body: on ARM `clang -O3`, used for C and C++, joins a multiplication and an addition into one fused instruction (`-ffp-contract=on` is its default), which rounds once. Fledge and Rust round each operation; Fledge does so to print the same in every mode.
- trees: C, C++ and Rust free every node by itself. Fledge frees everything a loop round made at once.
- words and text: C reads and writes one buffer, the others make a text per word or cell.

**The numbers below are older than the last changes to Fledge and cover only the first five programs; new ones for all ten, with memory and size, will follow.**
Median of 7 runs on a 2-core Intel Xeon at 2.1 GHz; rustc 1.97 (LLVM 22), clang 18, NASM 2.16.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Lower is better. `python3 bench/marks.py bench/README.md && python3 bench/charts.py bench/README.md` redraws marks and charts.

Run time in seconds:

<!-- chart: run-time-xeon unit=" s" title="Run time, 2-core Intel Xeon" caption="Intel Xeon 2.1 GHz, Linux, older Fledge" -->
![Run time, 2-core Intel Xeon](charts/run-time-xeon.svg)

| | Fledge release | Fledge fast | Rust | C | C++ | ASM x86 |
|---|---:|---:|---:|---:|---:|---:|
| fib(42) | 1.64 | 🔴 1.77 | 1.12 | 🟢 **1.02** | 1.11 | 1.54 |
| sieve, 50M | 🟢 **0.29** | 0.32 | 🔴 0.36 | 0.31 | 0.30 | 0.34 |
| matrix multiply, 800x800 | 0.19 | 🔴 0.49 | 0.18 | 0.19 | 🟢 **0.17** | 0.20 |
| n-body, 5M steps | 🔴 0.40 | 0.33 | 🟢 **0.27** | 0.35 | 0.35 | 0.30 |
| collatz, 5M | 🟢 **1.01** | 🔴 1.40 | 1.06 | 🟢 **0.99** | 🟢 **1.02** | 🟢 **1.01** |

<!-- flagship -->

Flagship: `bench/flagship` is logscope, one realistic program of about 750 lines written the usual way in Fledge
and in Rust (serde, regex, csv, rusqlite, rayon). It reads 290 MB of JSON-lines access logs, 77 MB of CSV
application logs and a SQLite table of users, and prints a JSON report (routes with latency percentiles, hours,
sessions, top users joined with their plans, timeouts, failed logins, slow queries); both print the same report
byte for byte. On all cores Fledge runs faster than Rust. Rust takes 4.5 to 14 times as long to check and build it; Fledge's
program is 3.8 times smaller and its source has 6% fewer tokens. Fledge needs 2.5 times the memory of Rust
(2.0 GB against 0.8 GB; see the open problems there). Of 38 typical agent mistakes put into both, one
`fledge fix` repairs 17, one `cargo fix` 8, and any of four Rust fix tools 16; Fledge's messages are
48% shorter in tokens at the median. Apple M3 Ultra, best of 5, load up to 30, 2026-12-18, rustc 1.99.1 with
`lto = "thin"`, `codegen-units = 1`. Seconds; details in [bench/flagship](flagship/README.md):

<!-- chart: flagship-summary unit=" s" title="logscope (bench/flagship): Fledge and Rust" caption="M3 Ultra, 2026-12-18, load up to 30, best of 5" -->
![logscope (bench/flagship): Fledge and Rust](charts/flagship-summary.svg)

| | Fledge | Rust |
|---|---:|---:|
| run, all cores | 🟢 **0.647** | 🔴 1.06 |
| run, 1 thread | 🟢 **2.03** | 🔴 2.1 |
| check | 🟢 **0.0161** | 🔴 0.176 |
| release build, clean | 🟢 **0.916** | 🔴 9.95 |
| release build after a change of one function | 🟢 **0.36** | 🔴 5.18 |

<!-- /flagship -->

Build time of a larger program: `bench/big` is minidb, a small in-memory database (tables of structs, CSV loading,
hash indexes, a lexer and parser for a query language, joins, grouping, sorting, a text report) of about 3,000 lines
in 9 files, written the same way in every language; all four print the same 363 lines.
`python3 bench/run.py 7 --build-time` measures it. C and C++ compile their files at the same time, as `make -j` would, then link.
Fledge cuts its C into units of about 20 KB, compiles them at the same time and keeps the object files in a cache
(`~/Library/Caches/fledge` on macOS, `$XDG_CACHE_HOME/fledge` elsewhere; `FLEDGE_CACHE=off` turns it off):
"optimised build" starts with an empty cache, "nothing changed" builds again with a full one, and "a change in one file"
adds a function to one file (rustc with `-Cincremental` in the last two rows).
Before this, Fledge compiled one C file and needed 1,120 ms for the optimised build.
Apple M3 Ultra, macOS 15.6, median of 5 runs (`python3 bench/run.py 5 --build-time`), other jobs running (load about 23), 18 December 2026; rustc 1.99.1, Apple clang 17. Milliseconds:

<!-- chart: build-time-m3 unit=" ms" title="Build time of bench/big (minidb, 3,000 lines)" caption="M3 Ultra, macOS 15.6, 18 December 2026, load ~23, median of 5" -->
![Build time of bench/big (minidb, 3,000 lines)](charts/build-time-m3.svg)

| | Fledge | Rust | C | C++ |
|---|---:|---:|---:|---:|
| check only | 🟢 **10.6** | 120 | 56.8 | 🔴 368 |
| debug build | 🟢 **63.3** | 287 | 122 | 🔴 591 |
| optimised build | 418 | 686 | 🟢 **200** | 🔴 1010 |
| optimised build again, nothing changed | 🟢 **80.8** | 🔴 177 | – | – |
| optimised build after a change in one file | 398 | 204 | 🟢 **123** | 🔴 608 |
| run time of the optimised program | 🟢 **364** | 🔴 917 | 530 | 591 |

The same program in the other compiled languages (bench/big/cs, java, kt, go, swift, zig: 2,668 lines of C#, 2,379 of Java,
2,131 of Kotlin, 2,480 of Go, 2,224 of Swift, 2,227 of Zig; all print the same), in the same call. What each row runs:
C# `dotnet build` (debug; with `ProduceOnlyReferenceAssembly` for "check only") and `dotnet build -c Release` (JIT) or
`dotnet publish -p:PublishAot=true` (AOT), with the build server running and packages restored; Java `javac` (a hidden
`-XDshould-stop.ifNoError=FLOW` for "check only"; one kind of build, so debug and optimised are the same, plus `jar`; after a change
only the changed file is compiled again); Kotlin `kotlinc` (no check-only mode; after a change only the changed file);
Go `go vet`, `go build -gcflags=-N -l`, `go build` (Go caches packages, so a source change is made before each clean build);
Swift `swiftc -typecheck`, `-Onone`, `-O` (whole module, so a change builds everything again); Zig `build-exe -fno-emit-bin`,
`-O Debug`, `-O ReleaseSafe` with an empty cache ("nothing changed" is `zig build`, whose cache holds the result;
`zig build-exe` keeps none). Run time is the whole process, as above. Milliseconds, median of 5, load about 23:

<!-- chart: langs-build-time-m3 unit=" ms" title="Build time of minidb against C#, Java, Kotlin, Go, Swift, Zig" caption="M3 Ultra, macOS 15.6, 18 December 2026, load ~23, median of 5" -->
![Build time of minidb against C#, Java, Kotlin, Go, Swift, Zig](charts/langs-build-time-m3.svg)

| | Fledge | Rust | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| check only | 🟢 **10.6** | 120 | 751 | – | 674 | – | 117 | 🔴 782 | 285 |
| debug build | 🟢 **63.3** | 287 | 682 | – | 727 | 🔴 7850 | 371 | 1580 | 4330 |
| optimised build | 🟢 **418** | 686 | 965 | 3810 | 1640 | 12500 | 527 | 9820 | 🔴 19400 |
| optimised build again, nothing changed | 🟢 **80.8** | 177 | 637 | 🔴 1420 | – | – | 273 | – | 200 |
| optimised build after a change in one file | 398 | 🟢 **204** | 832 | 3850 | 1170 | 4980 | 390 | 5160 | 🔴 11500 |
| run time of the optimised program | 🟢 **364** | 917 | 1140 | 799 | 1500 | 🔴 1780 | 1170 | 1680 | 425 |

The generated program of 2,000 functions used before is gone: clang computed most of it while compiling, so it measured little real work.

Apple M3 Ultra, macOS 15.6, best of 5 runs (`python3 bench/run.py 5 --min PROGRAM`, one program per call, other jobs running, load 14-31), 18 December 2026, all branches merged; rustc 1.99.1, Apple clang 17. Single runs can be wrong by 50 to 120 ms: [the clock of macOS](#the-clock-of-macos). Run time in seconds:

<!-- chart: run-time-m3 unit=" s" title="Run time, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5; fib, matmul, nbody, sieve, sort, trees: 21 December 2026, load 13-8, median of 7" -->
![Run time, Apple M3 Ultra](charts/run-time-m3.svg)

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt | Zero |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.39** | 🟢 **0.387** | 0.971 | 0.737 | 0.698 | 0.696 | 0.935 | 0.556 | 🔴 1.64 |
| sieve, 50M | 0.152 | 0.151 | 🔴 0.181 | 0.161 | 0.159 | 0.16 | 0.159 | 🟢 **0.107** | – |
| matrix multiply, 800x800 | 0.0777 | 0.0777 | 🔴 0.294 | 0.0771 | 0.0766 | 0.0768 | 0.153 | 🟢 **0.0355** | – |
| n-body, 5M steps | 0.123 | 0.124 | 🔴 0.207 | 0.131 | 0.125 | 0.125 | 🔴 0.203 | 🟢 **0.118** | – |
| collatz, 5M | 0.659 | 0.65 | 0.9 | 0.662 | 0.653 | 0.659 | 0.89 | 🟢 **0.425** | 🔴 3.68 |
| words | 0.17 | 0.172 | 0.228 | 🔴 0.272 | 🟢 **0.0882** | 0.204 | – | – | – |
| trees | 🟢 **0.031** | 🟢 **0.031** | 0.053 | 0.183 | 🔴 0.339 | 🔴 0.327 | – | – | – |
| sort | 🟢 **0.0575** | 0.0797 | 0.0753 | 0.283 | 🔴 0.356 | 0.237 | – | – | – |
| text | 🟢 **0.105** | 🟢 **0.105** | 0.166 | 0.174 | 0.142 | 🔴 0.264 | – | – | – |
| pipeline | 🟢 **0.0135** | 0.0597 | 🔴 0.121 | 0.0492 | 0.0474 | 0.0705 | – | – | – |

Peak memory in MB, same runs. Before loops that store into older data got their own arena for each round
(spec/memory.md), Fledge release needed 179 MB for words and 202 MB for text; now each round's words and cells are freed.

<!-- chart: memory-m3 unit=" MB" title="Peak memory, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5; fib, matmul, nbody, sieve, sort, trees: 21 December 2026, load 13-8, median of 7" -->
![Peak memory, Apple M3 Ultra](charts/memory-m3.svg)

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt | Zero |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **1.16** | 🟢 **1.16** | 🟢 **1.16** | 🔴 1.38 | 🟢 **1.16** | 🟢 **1.17** | 🟢 **1.16** | 🟢 **1.16** | 🟢 **1.14** |
| sieve, 50M | 48.9 | 48.9 | 48.9 | 49.1 | 48.9 | 48.9 | 48.9 | 48.9 | – |
| matrix multiply, 800x800 | 15.9 | 15.9 | 15.9 | 16.1 | 15.9 | 15.9 | 15.9 | 15.9 | – |
| n-body, 5M steps | 1.2 | 1.2 | 1.22 | 🔴 1.39 | 🟢 **1.16** | 🟢 **1.17** | 🟢 **1.17** | 🟢 **1.17** | – |
| collatz, 5M | 1.19 | 1.19 | 1.19 | 🔴 1.39 | 🟢 **1.16** | 🟢 **1.17** | 🟢 **1.16** | 🟢 **1.16** | 🟢 **1.14** |
| words | 110 | 110 | 110 | 🔴 179 | 🟢 **25** | 🔴 175 | – | – | – |
| trees | 9.2 | 9.2 | 9.2 | 🟢 **8.8** | 🟢 **9.05** | 🔴 11.6 | – | – | – |
| sort | 82.9 | 81.9 | 🔴 98 | 71.5 | 🟢 **24.1** | 94.3 | – | – | – |
| text | 105 | 105 | 🔴 157 | 81.1 | 🟢 **39** | 110 | – | – | – |
| pipeline | 21.1 | 🟢 **20.3** | 🔴 57.8 | 🟢 **20.5** | 🟢 **20.2** | 🟢 **20.3** | – | – | – |

Size of the built program in KB, same builds. macOS on ARM64 lays a program out on disk in pages of 16 KB, so sizes are
compared in pages: two programs that take as many pages tie (bench/marks.py).
Fledge release is built with `--shared-runtime`: the runtime is in a library next to the program and is not counted,
as the C library of the system is not counted for C. C#, Java and Kotlin are measured with the runtime they need, in the
smallest standard build: Java and Kotlin with a jlink image of only the modules they use, C# self-contained, trimmed,
in one file (C# AOT is that already); they are compared with "Fledge static", the usual release build (bench/sizes.py).

<!-- chart: size-m3 unit=" KB" title="Size of the built program, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5; fib, matmul, nbody, sieve, sort, trees: 21 December 2026, load 13-8, median of 7; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![Size of the built program, Apple M3 Ultra](charts/size-m3.svg)

| | Fledge release | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt | Zero |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **32.9** | 🟢 **37.7** | 🔴 460 | 🟢 **32.7** | 🟢 **35.2** | 🟢 **32.7** | 🟢 **32.7** | 52.6 |
| sieve, 50M | 🟢 **33.6** | 54.6 | 🔴 460 | 🟢 **32.7** | 🟢 **35.4** | 🟢 **32.8** | 🟢 **32.9** | – |
| matrix multiply, 800x800 | 🟢 **33.7** | 90.3 | 🔴 460 | 🟢 **32.7** | 🟢 **35.3** | 🟢 **32.9** | 🟢 **32.9** | – |
| n-body, 5M steps | 🟢 **32.9** | 54.5 | 🔴 460 | 🟢 **32.6** | 🟢 **35.2** | 49 | 49 | – |
| collatz, 5M | 🟢 **32.9** | 🟢 **37.6** | 🔴 460 | 🟢 **32.7** | 🟢 **35.2** | 🟢 **32.8** | 🟢 **32.7** | 52.5 |
| words | 🟢 **36.3** | 90 | 🔴 479 | 🟢 **33** | 🟢 **39** | – | – | – |
| trees | 🟢 **33.5** | 55 | 🔴 460 | 🟢 **32.8** | 🟢 **35.4** | – | – | – |
| sort | 🟢 **36.5** | 73.2 | 🔴 480 | 🟢 **32.9** | 🟢 **37.5** | – | – | – |
| text | 🟢 **34.2** | 89.9 | 🔴 477 | 🟢 **32.9** | 🟢 **37.7** | – | – | – |
| pipeline | 🟢 **36.3** | 54.5 | 🔴 460 | 🟢 **32.7** | 🟢 **35.4** | – | – | – |

n-body was 0.166 s in release builds before two changes: struct literals of one array literal now share one block, and a loop keeps the fields it changes of one struct in C locals, after checking that no other variable holds the same struct (see src/cache.rs).
Fledge fast (`fledge build` without `--release`) has no unrolling or vector instructions, so matmul and fib stay behind there.

ASM x86 and ASM ARM are plain hand-written assembly: one step of the source at a time, values kept in memory, no unrolling or vector instructions.
So they lose to compilers, which turn the second call of fib into a loop, use NEON or SSE for matmul, keep the bodies of n-body in registers and schedule the loops.
ASM ARM opt (`bench/*/*.arm64.opt.s`) does these things by hand and more (a 4x8 register block in matmul, all trailing halvings at once in collatz, counting the last primes 16 bytes at a time), and is then the fastest.

Size of the source code in tokens, without comments, Fledge as `fledge fmt` writes it (tabs, no blanks around binary operators) (`node bench/tokens.cjs`, tokenizer o200k_base):

<!-- chart: tokens title="Size of the source in tokens" caption="tokenizer o200k_base" -->
![Size of the source in tokens](charts/tokens.svg)

| | Fledge | Rust | C | C++ | ASM x86 | C# | Java | Kotlin | Go | Swift | Zig | Zero |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| collatz | 🟢 **117** | 144 | 152 | 148 | 🔴 279 | 🟢 **120** | 137 | 128 | 141 | 134 | 220 | 224 |
| fib | 🟢 **31** | 55 | 66 | 67 | 🔴 225 | 37 | 60 | 45 | 68 | 44 | 129 | 113 |
| matmul | 🟢 **130** | 207 | 243 | 217 | 🔴 869 | 158 | 191 | 140 | 191 | 148 | 337 | – |
| nbody | 851 | 904 | 899 | 897 | 🔴 1573 | 855 | 909 | 815 | 🟢 **779** | 870 | 988 | – |
| pipeline | 🟢 **83** | 127 | 187 | 160 | – | 100 | 140 | 103 | 129 | 110 | 🔴 230 | – |
| sieve | 🟢 **81** | 128 | 139 | 134 | 🔴 254 | 88 | 117 | 99 | 113 | 123 | 226 | – |
| sort | 🟢 **168** | 222 | 🔴 441 | 283 | – | 180 | 235 | 176 | 241 | 203 | 405 | – |
| text | 🟢 **182** | 238 | 🔴 542 | 489 | – | 208 | 262 | 210 | 238 | 222 | 471 | – |
| trees | 🟢 **160** | 221 | 317 | 267 | – | 174 | 210 | 170 | 207 | 244 | 🔴 437 | – |
| words | 🟢 **233** | 303 | 🔴 889 | 410 | – | 244 | 326 | 246 | 333 | 263 | 564 | – |
| **total** | 🟢 **2036** | 2549 | 3875 | 3072 | – | 2164 | 2587 | 2132 | 2440 | 2361 | 🔴 4007 | – |

### Against C#, Java, Kotlin, Go, Swift and Zig

The same ten programs, written as usual in six more compiled languages with their standard libraries
(bench/NAME/NAME.cs, .java, .kt, .go, .swift, .zig; built by [bench/langs.py](langs.py)); all print the same.
They are measured in the same runs as the table above (all but its Zero column), interleaved with it, so Fledge,
Rust and C are repeated here.

- C#: .NET 10, `dotnet publish -c Release`; "C#" runs on the JIT (tiered, with dynamic PGO), "C# AOT" is NativeAOT.
- Java: OpenJDK 25 (LTS), `javac` and `java -cp`, default flags (G1). Kotlin 2.5 runs on the same JVM.
  GraalVM native-image is left out: it needs about 1 GB of disk that this machine did not have.
- Go 1.27 (`go build`), Swift 6.2 (`swiftc -O`), Zig 0.17 (`-O ReleaseSafe`).
- Times are whole processes, as for every other column: JVM and .NET start-up, class loading and JIT warm-up
  count. That is what an agent waits for when it runs a program once. In one JVM after warm-up, fib(42) takes
  0.64 s and matmul 0.12 s (bench/run.py measures 0.688 s and 0.188 s from the command line).
- Safety: Fledge, Swift and Zig ReleaseSafe check array bounds and integer overflow; Rust, C#, Java, Kotlin and
  Go check bounds but let integers wrap; C checks neither. "Zig fast" is ReleaseFast, which drops both checks.
- Sizes: C# is its .dll (it needs the .NET runtime, about 70 MB), Java its .jar and Kotlin its .jar with the
  Kotlin library (both need a JVM, about 300 MB); the others are the whole program.
- Swift runs its code inside `func main()`: variables at the top of main.swift are globals, checked on every access
  (matmul took 0.99 s that way). Go sorts with `slices.SortStableFunc`; `sort.SliceStable` took 2.6 s on sort.

Run time in seconds:

<!-- chart: langs-run-time-m3 unit=" s" title="Run time against C#, Java, Kotlin, Go, Swift, Zig" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5; fib, matmul, nbody, sieve, sort, trees: 21 December 2026, load 13-8, median of 7" -->
![Run time against C#, Java, Kotlin, Go, Swift, Zig](charts/langs-run-time-m3.svg)

| | Fledge release | Rust | C | C# | C# AOT | Java | Kotlin | Go | Swift | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.39** | 0.737 | 0.698 | 0.741 | 🔴 1.14 | 0.684 | 0.689 | 0.808 | 0.929 | 0.924 | 0.741 |
| sieve, 50M | 🟢 **0.152** | 0.161 | 0.159 | 🔴 0.193 | 0.167 | 🔴 0.197 | 🔴 0.194 | 🟢 **0.151** | 0.183 | 🟢 **0.148** | 🟢 **0.148** |
| matrix multiply, 800x800 | 🟢 **0.0777** | 🟢 **0.0771** | 🟢 **0.0766** | 🔴 0.337 | 0.191 | 0.171 | 0.177 | 0.156 | 🟢 **0.0787** | 0.155 | 0.154 |
| n-body, 5M steps | 🟢 **0.123** | 0.131 | 🟢 **0.125** | 🔴 0.394 | 0.209 | 0.254 | 0.264 | 0.185 | 0.201 | 🟢 **0.126** | 🟢 **0.125** |
| collatz, 5M | 🟢 **0.659** | 🟢 **0.662** | 🟢 **0.653** | 0.88 | 🔴 1.06 | 0.955 | 0.855 | 0.897 | 1.02 | 🔴 1.05 | 🟢 **0.663** |
| words | 0.17 | 0.272 | 🟢 **0.0882** | 🔴 0.731 | 0.709 | 0.425 | 0.442 | 0.283 | 0.69 | 0.193 | 0.158 |
| trees | 🟢 **0.031** | 0.183 | 0.339 | 0.146 | 0.0815 | 0.0809 | 0.0868 | 0.0894 | 🔴 0.57 | 0.0513 | 0.045 |
| sort | 🟢 **0.0575** | 0.283 | 0.356 | 🔴 0.897 | 0.794 | 0.852 | 0.842 | 0.852 | 0.21 | 0.492 | 0.528 |
| text | 0.105 | 0.174 | 0.142 | 0.391 | 0.345 | 0.444 | 0.409 | 0.277 | 🔴 1.14 | 0.132 | 🟢 **0.0899** |
| pipeline | 🟢 **0.0135** | 0.0492 | 0.0474 | 0.208 | 🔴 0.868 | 0.117 | 0.545 | 0.0795 | 0.0974 | 0.0797 | 0.0745 |

Peak memory in MB:

<!-- chart: langs-memory-m3 unit=" MB" title="Peak memory against C#, Java, Kotlin, Go, Swift, Zig" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5; fib, matmul, nbody, sieve, sort, trees: 21 December 2026, load 13-8, median of 7" -->
![Peak memory against C#, Java, Kotlin, Go, Swift, Zig](charts/langs-memory-m3.svg)

| | Fledge release | Rust | C | C# | C# AOT | Java | Kotlin | Go | Swift | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **1.16** | 1.38 | 🟢 **1.16** | 36 | 6.25 | 39.7 | 🔴 41.2 | 4.08 | 1.52 | 1.5 | 1.31 |
| sieve, 50M | 🟢 **48.9** | 🟢 **49.1** | 🟢 **48.9** | 82.3 | 53.5 | 🔴 87.7 | 🔴 89.2 | 52.7 | 🟢 **49.2** | 🟢 **49.2** | 🟢 **49** |
| matrix multiply, 800x800 | 🟢 **15.9** | 🟢 **16.1** | 🟢 **15.9** | 51.6 | 20.8 | 56.8 | 🔴 61.3 | 19.9 | 🟢 **16.2** | 🟢 **16.2** | 🟢 **16** |
| n-body, 5M steps | 1.2 | 1.39 | 🟢 **1.16** | 35.9 | 6.3 | 40.8 | 🔴 43.3 | 3.97 | 1.52 | 1.5 | 1.34 |
| collatz, 5M | 🟢 **1.19** | 1.39 | 🟢 **1.16** | 36.3 | 6.05 | 40.3 | 🔴 41.7 | 3.91 | 1.52 | 1.52 | 1.33 |
| words | 110 | 179 | 🟢 **25** | 225 | 191 | 🔴 557 | 🔴 557 | 195 | 305 | 110 | 91.7 |
| trees | 9.2 | 8.8 | 9.05 | 55.5 | 22.9 | 🔴 178 | 🔴 180 | 16.8 | 15.7 | 3.52 | 🟢 **3.38** |
| sort | 82.9 | 71.5 | 🟢 **24.1** | 175 | 150 | 🔴 187 | 🔴 192 | 90.3 | 56.5 | 53 | 44.9 |
| text | 105 | 81.1 | 🟢 **39** | 282 | 247 | 555 | 🔴 592 | 125 | 130 | 61.2 | 58.9 |
| pipeline | 21.1 | 🟢 **20.5** | 🟢 **20.2** | 55.9 | 44.5 | 62.2 | 🔴 775 | 23.9 | 🟢 **20.6** | 🟢 **20.6** | 🟢 **20.4** |

Size of the built program in KB (C#, Java and Kotlin without their runtime; Fledge, Rust and C as in the size table
above, built later than the rest, with dead code stripped from Fledge programs):

<!-- chart: langs-size-m3 unit=" KB" title="Program size against C#, Java, Kotlin, Go, Swift, Zig" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5; fib, matmul, nbody, sieve, sort, trees: 21 December 2026, load 13-8, median of 7; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![Program size against C#, Java, Kotlin, Go, Swift, Zig](charts/langs-size-m3.svg)

| | Fledge release | Fledge static | Rust | C | C# | C# AOT | Java | Kotlin | Go | Swift | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **32.9** | 🟢 **34.8** | 460 | 🟢 **32.7** | 1.32e+04 | 1.21e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.36e+03 | 49.5 | 516 | 388 |
| sieve, 50M | 🟢 **33.6** | 🟢 **34.9** | 460 | 🟢 **32.7** | 1.32e+04 | 1.21e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.36e+03 | 49.8 | 516 | 388 |
| matrix multiply, 800x800 | 🟢 **33.7** | 🟢 **34.9** | 460 | 🟢 **32.7** | 1.32e+04 | 1.22e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.36e+03 | 50.5 | 517 | 388 |
| n-body, 5M steps | 🟢 **32.9** | 🟢 **34.8** | 460 | 🟢 **32.6** | 1.32e+04 | 1.22e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.36e+03 | 52.4 | 516 | 388 |
| collatz, 5M | 🟢 **32.9** | 🟢 **34.8** | 460 | 🟢 **32.7** | 1.32e+04 | 1.21e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.36e+03 | 49.5 | 516 | 388 |
| words | 🟢 **36.3** | 🟢 **51.4** | 479 | 🟢 **33** | 1.32e+04 | 1.58e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.38e+03 | 57.9 | 535 | 405 |
| trees | 🟢 **33.5** | 🟢 **51.1** | 460 | 🟢 **32.8** | 1.32e+04 | 1.21e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.37e+03 | 51.5 | 517 | 388 |
| sort | 🟢 **36.5** | 🟢 **68.3** | 480 | 🟢 **32.9** | 1.32e+04 | 1.26e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.37e+03 | 54.1 | 551 | 421 |
| text | 🟢 **34.2** | 🟢 **51.4** | 477 | 🟢 **32.9** | 1.32e+04 | 1.22e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.41e+03 | 56.1 | 518 | 389 |
| pipeline | 🟢 **36.3** | 🟢 **51.9** | 460 | 🟢 **32.7** | 1.32e+04 | 1.24e+03 | 2.97e+04 | 🔴 3.54e+04 | 🔴 2.36e+03 | 50.3 | 516 | 388 |

Fledge release is the fastest of these languages, or within noise of the fastest (Go is 3% ahead on sieve), on every
program but two: Zig with ReleaseFast (no checks) is faster on words (0.158 s against 0.17) and text (0.090 against
0.105); Zig with the same checks as Fledge is not. JVM and .NET programs pay 40 to 100 ms of start-up and warm-up in each run and
use 35 to 600 MB; a Go program starts at 4 MB. Zig needs less memory than Fledge on trees, sort and text
(it frees each tree at once and keeps names in one buffer), Swift on sort. Of the programs that need no installed
runtime, C's are the smallest (33 KB); Swift's (50 to 58 KB) and Fledge's (51 to 72 KB) are close. In tokens, Kotlin (2,132),
C# (2,164) and Fledge (2,174) are within 3% of each other; Swift, Go, Java, Rust and Zig need more. The build time of minidb: Fledge checks and builds faster
than all of them; Go's optimised build (527 ms) is close, and Rust and Go are faster after a change in one file.

[Rattle](https://github.com/anthropics/rattle) takes ordinary Rust files, so its tokens and lines for these programs would equal Rust's; not compiled with Rattle yet (`bench/rattle`).

Ten small programs do not describe a language; treat these numbers as a first look.

## Fledge vs Zero

[Zero](https://github.com/vercel-labs/zerolang) (zerolang, Vercel Labs, Apache-2.0) also calls itself a language for
agents. Its releases changed course: up to **0.3.4** (13 June 2026) it is a typed systems language with `.0` source
files, a "program graph" store (`zero.graph`) that agents edit with `zero patch`, its own native backend and agent
tools (`zero check --json`, `zero explain`, `zero fix --plan`, `zero skills`). From **0.10** (14 December 2026;
latest 0.12.0, main at 6fdb489) it is a different thing: programs are written directly as x86-64 machine code in hex,
for Linux x86-64 only, with a verifier and a sandbox. 0.12 cannot express or run these programs on this Mac (it
verifies hex here, but runs only on Linux x86-64), so everything below is **Zero 0.3.4** (build 5b3a90a, the official
darwin-arm64 release binary), built with its supported direct backend, `--profile release-fast`.
Files: [bench/zero/](zero/).

**What Zero 0.3.4 can express.** Its compiled subset has no heap (`PageAlloc`/`GeneralAlloc` "do not lower to direct
backends yet", BLD004), at most 128 KiB of fixed arrays per function (MEM003), no `f32`/`f64` locals (BLD004, also
in its experimental LLVM backend), no `sqrt`, no bit operators or shifts (`&`, `>>`: parse error), no `+=`, no text
constants, no `World` passed to a helper function, no growable arrays, maps or comparator sort (`std.sort` is
insertion sort of ints), and formats only `i32`, `u32`, `usize`. Of the ten programs only **fib** and **collatz** port
one to one ([fib.0](fib/fib.0), [collatz.0](collatz/collatz.0)); sieve (50 MB of flags), matmul and
n-body (floats), words, trees, sort, text and pipeline (heap, maps, records) do not. minidb and logscope do not
either (heap, floats, files, regex, SQLite, threads).

`python3 bench/zero/bench.py 7`: best of 7, all versions interleaved, M3 Ultra, macOS 15.6, 21 December 2026,
load 11-20 (other programs running). Single runs can be wrong by 50 to 120 ms: [the clock of macOS](#the-clock-of-macos). Run time in seconds:

<!-- chart: zero-run unit=" s" title="Fledge vs Zero 0.3.4: run time" caption="M3 Ultra, macOS 15.6, 21 December 2026, load 11-20, best of 7" -->
![Fledge vs Zero 0.3.4: run time](charts/zero-run.svg)

| | Fledge release | Fledge fast | Rust | C | Zero |
|---|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.387** | 0.976 | 0.724 | 0.685 | 🔴 1.6 |
| collatz, 5M | 🟢 **0.626** | 0.86 | 🟢 **0.632** | 🟢 **0.628** | 🔴 3.55 |

Build time in ms (Zero: `zero import` of the source into its graph store plus `zero build`, cache emptied; a
rebuild from its cache takes ~20 ms):

<!-- chart: zero-build unit=" ms" title="Fledge vs Zero 0.3.4: build time" caption="M3 Ultra, macOS 15.6, 21 December 2026, load 11-20, best of 7" -->
![Fledge vs Zero 0.3.4: build time](charts/zero-build.svg)

| | Fledge release | Fledge fast | Rust | C | Zero |
|---|---:|---:|---:|---:|---:|
| fib(42) | 51 | 🟢 **44** | 91 | 52 | 🔴 318 |
| collatz, 5M | 51 | 🟢 **44** | 92 | 52 | 🔴 315 |

Size of the program in KB (peak memory is 1.14-1.39 MB for all, Zero lowest at 1.14):

<!-- chart: zero-size unit=" KB" title="Fledge vs Zero 0.3.4: program size" caption="M3 Ultra, macOS 15.6, 21 December 2026" -->
![Fledge vs Zero 0.3.4: program size](charts/zero-size.svg)

| | Fledge release | Fledge fast | Rust | C | Zero |
|---|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **33.7** | 🟢 **38.6** | 🔴 471 | 🟢 **33.4** | 53.8 |
| collatz, 5M | 🟢 **33.6** | 🟢 **38.5** | 🔴 471 | 🟢 **33.4** | 53.8 |

Source tokens (o200k_base, `node bench/tokens.cjs`): fib 47 Fledge / 113 Zero, collatz 123 / 224. Zero needs
explicit types on every local, `world.out.write` of a formatted `Maybe<Span<u8>>` instead of `print`, and `while`
with a counter.

**Errors and fixes, no LLM** (`python3 bench/zero/repair/repair.py`, [repair.json](zero/repair/repair.json)).
logscope's mistake set cannot go into Zero, so its kinds ([mutations.py](zero/repair/mutations.py): wrong
types, misspelt names, habits like `x++`, `or`, `===`, `null`, `let mut`, `;`, `.append`, `.unwrap()`, unhandled
errors, off-by-one, wrong comparison, assignment to a parameter, shadowing) were put into logstat, a small log summary
written in both ([logstat.fdg](zero/repair/logstat.fdg), [logstat.0](zero/repair/logstat.0)), 24 mistakes
in both plus 5 Zero-only ones (one of them is `x++`: Fledge now accepts it as
valid, so like `+=` it is a mistake in Zero only). Found by the compiler: 21 of 24 each; with `x++` in the list it was
21 against Zero's 22 of 25. Zero's readable `zero check` text is what its docs tell agents to read; its
`--json` adds ~400 tokens of fixed facts to every answer.

<!-- chart: zero-repair unit="" title="Fledge vs Zero: 24 mistakes in both" caption="no LLM; one run of the fix tool" higher -->
![Fledge vs Zero: 24 mistakes in both](charts/zero-repair.svg)

<!-- higher is better -->
| | Fledge | Zero |
|---|---:|---:|
| found by the compiler | 21 | 21 |
| first message points to the right line | 🟢 **21** | 🔴 20 |
| fixed by one run of the fix tool | 🟢 **9** | 🔴 0 |

<!-- chart: zero-error-tokens unit="" title="Compiler messages per mistake, tokens" caption="o200k_base; 20 mistakes that are compile errors in both" -->
![Compiler messages per mistake, tokens](charts/zero-error-tokens.svg)

| | Fledge JSON | Zero text | Zero JSON |
|---|---:|---:|---:|
| median | 🟢 **72.5** | 🟢 **72** | 🔴 484 |
| mean | 🟢 **76.2** | 79.9 | 🔴 517 |

Zero has `zero explain CODE` (as Fledge's `fledge explain`) and `zero fix --plan --json`, which names a repair kind
(`guard-maybe-payload`, `make-binding-mutable`, `initialize-missing-field`, ...; median 165 tokens) but writes
nothing and gave no concrete edit for any of the mistakes. Zero caught a 32-bit sum of bytes at compile time; in
Fledge it stops with FDG1017 only when the sum passes 2^31 (not with this data), and FDG2005 now warns where a loop
with literal bounds certainly passes it. A byte compared with a text and an unchecked write were Zero-only rows: in
Fledge the first is FDG0006 with a fix, and a failed `write_file` stops the program (FDG1014). Unchecked write:
Fledge now also has `fs.write` / `fs.append`, which return the failure as an error value. An index past the end
is a compile error in Fledge since FDG0030 (it is always out of range here); Zero reads on silently and prints a wrong
report.

**Agent accuracy** ([bench/zero/agent/](zero/agent/), [results.json](zero/agent/results.json)): ten
small tasks that fit Zero's subset (FizzBuzz, a sieve, gcd, Collatz, reversing words, parsing numbers with errors,
insertion sort, counting vowels, binary search, run-length encoding). Each was done once per language by a fresh
general-purpose subagent with only the language's docs (Fledge: SPEC.md, spec/errors.md, spec/strings.md, 7,060
tokens; Zero: its own `zero skills get language|stdlib|testing|diagnostics`, 17,320 tokens) and no compiler; I built
and ran the answers and gave errors back.

| | Fledge | Zero |
|---|---:|---:|
| compiles at first try | 10 / 10 | 9 / 10 |
| correct output in the end | 10 / 10 | 10 / 10 |
| fix rounds | 🟢 **0** | 🔴 1 |
| tokens of the answers, sum (o200k) | 🟢 **1,275** | 🔴 3,311 |
| agent tokens, median run | 🟢 **67,427** | 🔴 89,641 |
| agent tokens, sum of 10 | 🟢 **671,565** | 🔴 994,502 |

The one failure was Zero's undocumented rule that `World` cannot be passed to a helper function (BLD004 at build);
`zero check` alone accepts it. Agent tokens are mostly the docs read, so Zero's larger reference explains most of
the difference; the answers themselves are 2.6 times larger in Zero.

Caveats: Zero 0.3.4 is an early experiment (its README says so) and its authors have since moved to a different
design; only two of ten programs could be measured, both pure integer loops; the machine was loaded (24-34).
Zero wins two rows: lowest peak memory (1.14 MB, ties within 3% of C) and slightly shorter readable error messages.

## Threads

The same parallel programs in Fledge and other compiled languages, each with its own usual tools for threads, at a limit of 1, 4, 8, 16 and 28 threads. Seconds at the limit of 28 on an Apple M3 Ultra (20 performance and 8 efficiency cores), best of 3:

<!-- parallel -->

| | Fledge release | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 🟢 **0.134** | 0.149 | 0.154 | 0.142 | 0.216 | 🔴 0.417 | 0.346 | 0.264 | 0.221 | 0.15 |
| pmap | 🟢 **0.031** | 0.0347 | 0.0394 | 0.0474 | 0.0366 | 0.15 | 🔴 0.224 | 0.105 | 0.0389 | 0.0338 |
| pipe | 🟢 **0.235** | 🔴 18.8 | 6.3 | 0.861 | 0.643 | 0.832 | 1.02 | 1.61 | 0.623 | 12 |
| ptree | 🟢 **0.0392** | 0.742 | 0.558 | 0.299 | 0.181 | 0.163 | 0.344 | 1.66 | 🔴 4.96 | 2.54 |
| psort | 🟢 **0.108** | 0.599 | 0.171 | 0.168 | 0.311 | 0.467 | 🔴 0.869 | 0.379 | 0.215 | 0.219 |
| wcount | 🟢 **0.78** | 1.42 | 🔴 5.12 | 2.47 | 3.72 | 2.02 | 2.5 | 1.88 | 1.04 | 1.1 |
| utree | 🟢 **0.162** | 0.193 | 🟢 **0.166** | 0.169 | 0.209 | 0.257 | 🔴 0.377 | 🔴 0.37 | 0.2 | 0.304 |
| mandelbrot | 0.13 | 🔴 11.1 | 0.222 | 🟢 **0.121** | 1.47 | 0.504 | – | 0.333 | 0.128 | – |
| spectralnorm | 🟢 **0.0307** | 0.0767 | 🔴 1.15 | 0.0519 | 0.207 | 0.205 | – | 0.106 | 0.875 | – |
| fannkuchredux | 🟢 **0.725** | 1.46 | 1.68 | 0.816 | 4.19 | 1.23 | – | 0.9 | 🔴 24.2 | – |

<!-- /parallel -->

- psum adds up Collatz steps, pmap fills an array, pipe sends 2 million small messages through channels, ptree builds trees, psort sorts 50 million numbers, wcount counts words, utree is an uneven tree of tasks. The last rows are tasks of the Benchmarks Game with its published programs.
- On 20 December 2026 we repeated the seven workloads above for Fledge, Rust and Go on the same Mac.
  The other columns retain earlier results. Background programs were running. See the [dates and worker counts](parallel/README.md).
- Fledge release finished pipe in about 0.29 s with 28 workers. It still trails C and Go on pmap and Rust on wcount.
  The [channel charts](https://chromealex.github.io/fledge/bench/#channels) compare elapsed time and total CPU time separately.
- A limit is not a number used: some published programs have one thread (C mandelbrot, C++ spectral-norm, Swift fannkuch-redux) or set four or eight themselves (Go's three).

All thread counts, memory, the scripting languages, the method and its limits: [bench/parallel](parallel/README.md).

## Shaders

`fledge shader` turns Fledge into Metal Shading Language or SPIR-V. Five classic shaders were written in Fledge and by hand in MSL, WGSL, GLSL, HLSL, Slang and Rust (rust-gpu), and run on Metal on the same inputs (Apple M3 Ultra). Every result matches the hand-written MSL. Full tables, method and the remaining charts: [bench/shaders](shaders/README.md).

### GPU time, ms

![shaders: GPU time, ms](charts/shaders-gpu-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **0.342** | 🟢 **0.346** | 🟢 **0.338** | 🔴 0.671 | 🟢 **0.344** | 🟢 **0.342** | 0.418 | 🟢 **0.345** | 🟢 **0.347** |
| mandel | 0.343 | 0.343 | 🟢 **0.342** | 🔴 0.49 | 🟢 **0.339** | 0.343 | 0.343 | 🟢 **0.332** | 0.344 |
| pbr | 0.0569 | 0.0565 | 0.0572 | 0.0571 | 0.0563 | 0.0571 | 0.0571 | 0.058 | 0.0573 |
| reduce | 0.156 | 0.155 | 🟢 **0.146** | 🔴 0.161 | 🔴 0.157 | 🟢 **0.149** | 🔴 0.157 | 0.153 | 🔴 0.16 |
| particles | 🟢 **0.377** | 🟢 **0.378** | 🟢 **0.376** | 🟢 **0.387** | 🟢 **0.384** | 🟢 **0.383** | 🔴 0.388 | 🟢 **0.386** | 🟢 **0.384** |

### compile time, ms

![shaders: compile time, ms](charts/shaders-compile-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| blur | 4.8 | 🟢 **3.8** | 92.0 | 4.0 | 55.7 | 18.7 | 115.5 | 119.2 | 🔴 421.7 |
| mandel | 4.8 | 🟢 **3.7** | 25.7 | 🟢 **3.8** | 55.4 | 18.0 | 108.0 | 109.9 | 🔴 401.6 |
| pbr | 5.2 | 4.3 | 27.4 | 🟢 **4.0** | 113.7 | 35.9 | 123.0 | 126.4 | 🔴 426.4 |
| reduce | 4.9 | 🟢 **3.7** | 24.7 | 🟢 **3.8** | 56.2 | 18.0 | 104.9 | 106.9 | 🔴 399.6 |
| particles | 5.0 | 🟢 **3.9** | 25.1 | 🟢 **3.9** | 55.4 | 18.1 | 104.3 | 106.7 | 🔴 400.4 |

### source, tokens (o200k_base)

![shaders: source, tokens (o200k_base)](charts/shaders-tokens.svg)

| | fledge | msl | wgsl | glsl | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **204** | 257 | 283 | 260 | 259 | 242 | 🔴 362 |
| mandel | 🟢 **191** | 237 | 277 | 244 | 219 | 229 | 🔴 326 |
| pbr | 🟢 **637** | 🔴 758 | 🔴 771 | 692 | 671 | 687 | 🔴 779 |
| reduce | 🟢 **104** | 134 | 172 | 145 | 126 | 127 | 🔴 223 |
| particles | 🟢 **163** | 204 | 227 | 191 | 180 | 187 | 🔴 274 |

Compile time is one call of each compiler; for MSL that is `xcrun metal -c`, which also optimizes to AIR, so it is not the same work; for rust-gpu it is the whole builder process (cargo, rustc and the rust-gpu backend) after the source is touched. Fledge has the fewest tokens in every shader; Slang and HLSL come closest. Slang (2026.24.1), straight to MSL or through SPIR-V, and rust-gpu (0.11.0, through SPIR-V and SPIRV-Cross) run as fast as the hand-written MSL, except Slang's own MSL in `blur` (22% slower); slangc takes about 120 ms and rust-gpu about 0.5 s per shader, against about 5 ms for `fledge shader`.

Fourteen shaders of well-known open projects (Sascha Willems' Vulkan samples, the Khronos glTF renderer, AMD FidelityFX,
Bevy, a GPU prefix sum), ported to Fledge, Slang and Rust and compared with their originals: [shaders/real](shaders/real/README.md).

## Fledge as a scripting language

`fledge run file.fdg` checks the program, makes machine code in memory with Cranelift and runs it: there is no
build step, as with `node file.js` or `python3 file.py`. `fledge run --interpret file.fdg` runs it without making
machine code. Here both run the ten programs above from source, next to the usual scripting runtimes; the times
include start-up and, for Fledge, checking and compiling. These runtimes are not in the tables above, which are
for compiled programs.

The programs are the same ten, written as usual in each language with its standard library (bench/NAME/NAME.js,
.php, .py, .rb, .lua); every version prints the same. One .js runs on Node.js, Bun and Deno, one .py on CPython
and PyPy, one .lua on Lua and LuaJIT. `python3 bench/run.py --scripting` measures them; runtimes that are not
installed are left out.

Where the comparison is not like for like:

- LuaJIT has no integers, only 64-bit floats, and no bit operators or `//`. So the .lua files halve with `/`
  in collatz and split the multiplier of the random numbers in two (words, sort, text), which is exact in both.
- JavaScript numbers are floats too: words, sort and text compute the random numbers with `Math.imul`, and
  collatz uses `%` and `/`, which is slow in Node.js once the numbers pass 2^31.
- Ruby's `sort_by` and Lua's `table.sort` are not stable, so sort keeps equal keys in order with their position.
- PHP runs with opcache on and `memory_limit=-1`; "PHP JIT" adds `opcache.jit=tracing`.
- Fledge checks int overflow; the others do not (Python, Ruby and PHP switch to big or float numbers).

Apple M3 Ultra, macOS 15.6, 18 December 2026, all branches merged, `python3 bench/run.py --scripting` (median of
5 runs, start-up median of 20; this mode has no `--min`). Other jobs were running, with a load of 8-11. Node.js 22.23,
Bun 1.4.5, Deno 2.9.9, PHP 8.6.1, CPython 3.15.2, PyPy 8.1.1 (Python 3.12), Ruby 4.0.10 (arm64, Homebrew) with YJIT,
Lua 5.5.1 (`LUA=lua`; Lua 5.4 is no longer installed), LuaJIT 2.1.
Single runs can be wrong by 50 to 120 ms: [the clock of macOS](#the-clock-of-macos).
Fledge interp is the bytecode interpreter. Run time in seconds:

<!-- chart: scripting-run-time unit=" s" title="Run time from source" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 8-11, median of 5" -->
![Run time from source](charts/scripting-run-time.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.5 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 🟢 **0.986** | 4.53 | 1.69 | 1.11 | 1.87 | 8.08 | 5.37 | 🔴 16 | 5.45 | 3.09 | 13.2 | 1.28 |
| sieve | 🟢 **0.184** | 0.616 | 0.271 | 0.2 | 0.227 | 1.63 | 1 | 🔴 8.09 | 0.287 | 4.12 | 1.45 | 0.476 |
| matmul | 🟢 **0.295** | 3.45 | 0.571 | 0.383 | 0.492 | 6.16 | 5.19 | 🔴 60.7 | 0.86 | 11.4 | 18.4 | 0.667 |
| nbody | 🟢 **0.207** | 1.92 | 0.326 | 0.318 | 0.334 | 6.84 | 2.58 | 🔴 12.4 | 1.55 | 10.9 | 11.4 | 0.437 |
| collatz | 🟢 **0.876** | 4.63 | 9.69 | 2.05 | 2.71 | 5.3 | 3.35 | 🔴 74.9 | 1.62 | 2.91 | 23.5 | 3.03 |
| words | 🟢 **0.236** | 0.41 | 0.83 | 0.469 | 0.726 | 0.641 | 0.409 | 1.75 | 0.612 | 🔴 3.29 | 1.64 | 0.717 |
| trees | 🟢 **0.0775** | 0.217 | 0.172 | 0.173 | 0.141 | 0.805 | 0.648 | 2.07 | 0.501 | 0.859 | 🔴 2.32 | 0.636 |
| sort | 🟢 **0.0834** | 0.135 | 1.77 | 1.59 | 1.67 | 3.87 | 3.35 | 3.72 | 2.49 | 🔴 6.37 | 5.13 | 2.81 |
| text | 🟢 **0.139** | 0.226 | 0.633 | 0.529 | 0.558 | 0.331 | 0.282 | 0.765 | 0.293 | 0.936 | 🔴 2.26 | 1.87 |
| pipeline | 🟢 **0.121** | 0.727 | 3.56 | 0.566 | 1.99 | 🔴 5.17 | 4.95 | 2.53 | 0.355 | 4.06 | 2.07 | 0.202 |

Start-up, a program that prints hello, in milliseconds:

<!-- chart: scripting-startup unit=" ms" title="Start-up: hello world" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 8-11, median of 5" -->
![Start-up: hello world](charts/scripting-startup.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.5 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello world | 3.67 | 3.42 | 🔴 50.9 | 7.24 | 12.5 | 48.2 | 48.4 | 14.8 | 30.9 | 34.3 | 2.46 | 🟢 **2.31** |

Peak memory in MB:

<!-- chart: scripting-memory unit=" MB" title="Peak memory, run from source" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 8-11, median of 5" -->
![Peak memory, run from source](charts/scripting-memory.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.5 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 5.7 | 4.22 | 35.8 | 22.8 | 35.9 | 25.4 | 26.4 | 10.2 | 🔴 85.2 | 16 | 🟢 **1.47** | 1.67 |
| sieve | 🟢 **53.6** | 🟢 **52** | 84.4 | 72.6 | 86 | 73.1 | 74 | 57.9 | 85.7 | 398 | 🔴 1.02e+03 | 514 |
| matmul | 20.8 | 🟢 **19** | 53.9 | 54.1 | 56.3 | 57.4 | 58.1 | 🔴 84 | 53 | 31 | 46.1 | 26 |
| nbody | 6.11 | 4.52 | 🔴 40.2 | 26.7 | 🔴 41 | 25.8 | 26.7 | 10.8 | 🔴 40.3 | 16.2 | 🟢 **1.48** | 1.7 |
| collatz | 5.86 | 4.22 | 36.6 | 24.5 | 🔴 37.4 | 25.3 | 26.4 | 10.2 | 🔴 37.8 | 16 | 🟢 **1.47** | 1.59 |
| words | 115 | 204 | 413 | 🔴 625 | 365 | 359 | 339 | 359 | 464 | 355 | 75.8 | 🟢 **68.4** |
| trees | 14 | 🟢 **12.5** | 79.3 | 149 | 132 | 70.6 | 71.5 | 40.4 | 🔴 194 | 40.2 | 115 | 183 |
| sort | 🟢 **105** | 🟢 **103** | 184 | 210 | 238 | 242 | 243 | 279 | 🔴 330 | 200 | 211 | 213 |
| text | 🟢 **162** | 259 | 🔴 425 | 400 | 🔴 426 | 177 | 171 | 262 | 315 | 250 | 271 | 267 |
| pipeline | 🟢 **62.4** | 🟢 **60.8** | 598 | 577 | 🔴 688 | 525 | 526 | 209 | 76.5 | 167 | 120 | 65.7 |
| hello world | 5.3 | 4.12 | 33.1 | 17.4 | 29.7 | 25.3 | 26 | 10.2 | 🔴 35.1 | 15.3 | 🟢 **1.41** | 🟢 **1.39** |


`fledge run` is the fastest on every program, and starts in 3.6 ms, close to Lua, although it checks and compiles
first. The interpreter is faster than CPython, PHP without its JIT and Lua 5.5 on every program; on programs that
spend their time in the runtime (sort, text) it stays close to the JIT and ahead of the others, while on
calls and loops (fib, collatz) JITs such as LuaJIT, Bun and YJIT win.
