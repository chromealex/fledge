# The Computer Language Benchmarks Game

The ten tasks of [the Benchmarks Game](https://benchmarksgame-team.pages.debian.net/benchmarksgame/): Fledge ports
next to the fastest published programs of C, C++, Rust, Go, Java, C#, Swift (compiled table) and of Node.js, Python,
PyPy, PHP, Ruby, Lua (interpreters table). Nothing here is submitted to the site.

## Source

- Repository: https://salsa.debian.org/benchmarksgame-team/benchmarksgame, commit
  `40296663ed350d5fe4a6ab5e367bab61cb77c219` (2025-03-07). Programs from its `public/download/benchmarksgame-sourcecode.zip`,
  measurements (to rank the programs) from `public/data/data.csv`, make lines and run lines from `public/program/*.html`,
  official outputs and inputs from `public/download/`.
- Licence: 3-Clause BSD (Revised BSD) for the site and every program; see `LICENSE` here, a copy of the repository's
  `LICENSE.md`. Contributors are named in each program's header.
- `khash.h` for the C k-nucleotide program (the site's `Include/`, not in the archive):
  https://github.com/attractivechaos/klib, MIT licence (in the file). A copy is in `include/`.
- `upstream/` (not in git) holds the clone and the unpacked archive: `git clone --depth 1 --filter=blob:limit=2m`
  of the repository above, then `unzip public/download/benchmarksgame-sourcecode.zip`.

## How programs were chosen

`bench.py select` walks the published programs of each task and language from fastest to slowest (by the site's
measurements at the largest n) and takes the first one that builds here (macOS 15.6, Apple M3 Ultra, arm64) without
changes and prints the official output. The copies in `programs/` are those programs byte for byte, except that
line ends are LF (git normalised the CRLF of the archive). Programs skipped on the way were x86-only (SSE/AVX
intrinsics, `std::arch::x86_64`), used GCC-only headers (`ext/pb_ds`), crates or modules that no longer build, or
printed something else here (often a macOS `fork`/`spawn` difference in Python). Each skip and its reason is in
`programs.json`.

| task | C | C++ | Rust | Go | Java | C# | Swift | Node.js | Python | PHP | Ruby | Lua |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| nbody | #6 (2 faster skipped) | #9 (2 faster skipped) | #3 (2 faster skipped) | #3 | #4 | #3 (4 faster skipped) | #3 | #6 | #1 | #3 | #3 | #2 |
| fannkuchredux | #5 (1 faster skipped) | #5 (1 faster skipped) | #4 (1 faster skipped) | #3 | #1 | #9 (1 faster skipped) | #8 (1 faster skipped) | #5 | #4 | #4 | #1 (1 faster skipped) | #1 |
| spectralnorm | #3 (4 faster skipped) | #1 (3 faster skipped) | #5 (1 faster skipped) | #4 | #3 | #3 (1 faster skipped) | #8 (1 faster skipped) | #6 | #4 | #1 | #5 | #1 |
| binarytrees | #5 (2 faster skipped) | #5 (1 faster skipped) | #5 | #2 | #7 | #7 | #4 | #6 | #4 | #7 | #4 (1 faster skipped) | #4 |
| mandelbrot | #8 (7 faster skipped) | #9 (4 faster skipped) | #4 | #2 (3 faster skipped) | #2 | #7 | #7 | #3 | #2 (1 faster skipped) | #3 | #2 (1 faster skipped) | #6 |
| fasta | #3 | #5 (2 faster skipped) | #7 | #2 | #4 (2 faster skipped) | #9 | #3 | #8 (1 faster skipped) | #3 (1 faster skipped) | #3 | #6 | #2 |
| knucleotide | #1 | none | #7 | #7 | #3 (1 faster skipped) | #6 (1 faster skipped) | #2 | #2 (1 faster skipped) | #8 (3 faster skipped) | #8 (1 faster skipped) | #1 | #2 |
| revcomp | #9 (1 faster skipped) | #1 (1 faster skipped) | #1 | #6 | #6 | #7 (1 faster skipped) | #1 | #2 | #5 | #3 | #4 | #2 |
| pidigits | #2 | #4 | #4 | #6 (4 faster skipped) | #1 (3 faster skipped) | #7 (3 faster skipped) | none | #2 (1 faster skipped) | #3 | #5 | #1 | none |
| regexredux | #5 | #6 | #6 (1 faster skipped) | #3 (2 faster skipped) | #3 (1 faster skipped) | #5 (1 faster skipped) | #4 | #3 | #2 | #1 | #3 | none |

none: C++ k-nucleotide (all three need GCC's `ext/pb_ds`), Swift pidigits (needs a `gmp` Swift module), Lua pidigits
and regex-redux (need the site's `bn` and regex C modules). Node.js fasta #5 (worker threads) passes at the check size
but gives different bytes from run to run at n=2,500,000, so #8 runs. PHP fannkuch-redux #4 (forks, and shares
memory under a key made from its file name and the clock) once printed a wrong checksum while other programs ran;
alone it agrees with C.

Builds follow the published make lines, with the same meaning on macOS: `gcc`/`g++` → Apple clang 17 with the same
`-O3 -fomit-frame-pointer`, `-std=`, `-D` and libraries, `-march=ivybridge` → `-mcpu=native`, `-fopenmp` → Homebrew
libomp; Rust: rustc 1.99 `-C opt-level=3 -C codegen-units=1 -C target-cpu=native`, the crates of the site from
crates.io in one Cargo project (`rust/`, GMP and PCRE2 of the system); Go 1.27 `go build`; Java: OpenJDK 27 with
the published JVM options; C#: .NET 10, Release, with `csharp/program.csproj` in place of the site's (not in the
archive); Swift 6.2 `swiftc -Ounchecked -wmo`. Interpreters run with the published options: `python3 -OO`
(Python 3.10; PyPy 3 runs the same Python program), `node` 22, `php -n` 8.6 with opcache and the tracing JIT,
`ruby --yjit` 3.4 (an x86-64 build under Rosetta 2 on this Mac), `lua` 5.5. Fledge: `fledge build --release --native`
(Fledge release), `fledge build` (Fledge fast), `fledge run --interpret` (Fledge interp) and `fledge run` (the JIT,
compile time included).

## The Fledge ports

`fdg/*.fdg`, written to the rules of each task's page ("How to implement"): the same algorithm as the published
programs, idiomatic Fledge, no tricks for the benchmark.

| task | notes |
|---|---|
| nbody | the plain C program's steps; `%.9f` is a small `fixed9` function (Fledge has no format widths) |
| fannkuchredux | the Rust #4 scheme: permutations in 24 blocks, `parallel for` over the blocks |
| spectralnorm | the power method, 10 rounds; each product's rows in `parallel for` |
| binarytrees | a node struct with optional children; the middle depths in `parallel for`; memory is Fledge's regions, no pool. Each node is allocated, as the rules ask: `make` sets the children after it made the node. Without that write the compiler (from 1.1) uses one constant for all leaves; the depth 18 then peaks at 17 MB instead of 33 MB, with 1.28 instead of 1.93 billion instructions. The tables do not use this |
| mandelbrot | 50 iterations, limit 2.0; rows in `parallel for`; the bitmap goes out with C's `write()` |
| fasta | the naive generator per letter, cumulative probabilities, linear search; a byte buffer and `write()` |
| knucleotide | one counting procedure, a Fledge map per length grown from empty, keys packed 2 bits a letter; the seven lengths in parallel |
| revcomp | reads all input (`read_input` grows its buffer), complement table, 60 letters a line, `write()` |
| pidigits | the C #1 spigot with GMP through `extern fn` (Fledge has no big integers; C, C++ and Rust use GMP too) |
| regexredux | Fledge's own `regex` module (a linear-time engine), variants counted in parallel, replacements one at a time |

Missing in Fledge, found here: a way to write bytes or text without a line break (mandelbrot, fasta and revcomp call
C's `write()` through `extern fn`), format widths and precisions (`%.9f`, `%.3f` are written by hand), and big integers.

## Checks

- `bench.py verify --small`: every column prints the official output at the check size (`expected/`).
- `bench.py verify`: every column prints what the C program prints at the measured sizes (md5 in `expected/sizes.json`).
- `tests/public.sh` (part of `tests/run.sh`) runs every Fledge port at the check size in all four modes (run,
  interpreter, build, build --release) against the official output; see `bench/public/tests.txt`.

## Results

Compiled table: official n (nbody 50,000,000, fannkuch-redux 12, spectral-norm 5,500, binary-trees 21, mandelbrot
16,000, fasta 25,000,000; k-nucleotide reads fasta 25,000,000, reverse-complement fasta 100,000,000, regex-redux fasta
5,000,000; pidigits 10,000). Interpreters table: smaller sizes of the site, so that every interpreter ends in seconds.
Wall time and peak resident memory of the whole process, best of 5. 🟢 best in row, 🔴 worst in row; values within 3%
of each other count as a tie. Single runs can be wrong by 50 to 120 ms: [the clock of macOS](../../README.md#the-clock-of-macos).

<!-- results -->

### compiled: run time, seconds

<!-- chart: public-clbg-compiled-time unit=" s" title="Benchmarks Game, compiled: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 8-17, best of 5" -->
![Benchmarks Game, compiled: run time, seconds](../../charts/public-clbg-compiled-time.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nbody 50000000 | 1.9 | 2.07 | 1.63 | 1.42 | 🟢 **1.35** | 1.66 | 2.09 | 🔴 2.33 | 1.74 |
| fannkuchredux 12 | 1.54 | 1.95 | 1.46 | 1.92 | 🟢 **0.805** | 4.19 | 1.27 | 0.911 | 🔴 24.2 |
| spectralnorm 5500 | 0.084 | 0.153 | 0.0747 | 🔴 1.15 | 🟢 **0.0503** | 0.205 | 0.198 | 0.104 | 0.873 |
| binarytrees 21 | 0.793 | 0.963 | 9.18 | 0.551 | 🟢 **0.203** | 2.15 | 0.615 | 8.3 | 🔴 100 |
| mandelbrot 16000 | 0.682 | 0.761 | 🔴 11 | 0.207 | 🟢 **0.113** | 1.45 | 0.458 | 0.31 | 0.119 |
| fasta 25000000 | 2.78 | 🔴 3.31 | 🟢 **0.573** | 0.731 | 🟢 **0.558** | 1.11 | 2.32 | 0.6 | 0.795 |
| knucleotide fasta 25000000 | 1.3 | 1.8 | 1.09 | – | 🟢 **0.448** | 0.655 | 1.23 | 1.89 | 🔴 2.54 |
| revcomp fasta 100000000 | 2.01 | 2.79 | 0.299 | 🔴 22 | 🟢 **0.243** | 0.49 | 1.07 | 0.56 | 0.487 |
| pidigits 10000 | 🟢 **0.302** | 🟢 **0.302** | 🟢 **0.302** | 0.451 | 0.473 | 0.795 | 4.41 | 🔴 4.77 | – |
| regexredux fasta 5000000 | 0.76 | 0.829 | 🟢 **0.46** | 1.3 | 0.479 | 7.7 | 2.1 | 0.701 | 🔴 9.18 |

### compiled: peak memory, MB

<!-- chart: public-clbg-compiled-memory unit=" MB" title="Benchmarks Game, compiled: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 8-17, best of 5" -->
![Benchmarks Game, compiled: peak memory, MB](../../charts/public-clbg-compiled-memory.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nbody 50000000 | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 1.4 | 4 | 🔴 42.7 | 35.7 | 2.5 |
| fannkuchredux 12 | 2.5 | 2.6 | 2.5 | 3.1 | 2.8 | 4.1 | 🔴 43.2 | 38.2 | 🟢 **1.5** |
| spectralnorm 5500 | 4.6 | 4.6 | 2.6 | 🟢 **1.6** | 3.4 | 5.3 | 🔴 47.3 | 38 | 2.9 |
| binarytrees 21 | 🔴 9.96e+03 | 8.42e+03 | 🟢 **136** | 1.39e+03 | 749 | 484 | 3.52e+03 | 1.38e+03 | 359 |
| mandelbrot 16000 | 63.9 | 64 | 🟢 **1.2** | 33.2 | 33.6 | 35.6 | 🔴 75 | 🔴 73.8 | 33.7 |
| fasta 25000000 | 🟢 **1.3** | 🟢 **1.3** | 1.5 | 2.5 | 2.1 | 12.6 | 🔴 39.6 | 36.3 | 21.3 |
| knucleotide fasta 25000000 | 389 | 389 | 160 | – | 🟢 **143** | 277 | 424 | 187 | 🔴 451 |
| revcomp fasta 100000000 | 🔴 2.42e+03 | 🔴 2.42e+03 | 🟢 **516** | 1.94e+03 | 🟢 **520** | 1.8e+03 | 2e+03 | 944 | 1.55e+03 |
| pidigits 10000 | 2.3 | 🟢 **2.1** | 2.3 | 2.6 | 2.6 | 10.7 | 🔴 418 | 50.2 | – |
| regexredux fasta 5000000 | 995 | 979 | 🟢 **168** | 380 | 202 | 410 | 970 | 656 | 🔴 1.66e+03 |

### interpreters

Not measured yet.

### System load during the runs

| task | started | load before | load after |
|---|---|---:|---:|
| nbody | 2026-12-18 19:24 | 🔴 10.5 | 🟢 **9.9** |
| fannkuchredux | 2026-12-18 19:25 | 10.3 | 10.1 |
| spectralnorm | 2026-12-18 20:32 | 🔴 11.9 | 🟢 **11.2** |
| binarytrees | 2026-12-18 20:33 | 🟢 **11.0** | 🔴 15.5 |
| mandelbrot | 2026-12-18 20:36 | 🟢 **14.9** | 🔴 17.1 |
| fasta | 2026-12-18 20:38 | 🔴 16.3 | 🟢 **11.4** |
| knucleotide | 2026-12-18 20:39 | 🟢 **11.2** | 🔴 14.1 |
| revcomp | 2026-12-18 20:40 | 🔴 13.7 | 🟢 **9.1** |
| pidigits | 2026-12-18 20:43 | 🔴 9.1 | 🟢 **8.2** |
| regexredux | 2026-12-18 20:44 | 🟢 **8.2** | 🔴 12.0 |

<!-- /results -->
