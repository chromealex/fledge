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
  https://github.com/attractivechaos/klib, MIT licence. Fetched to `upstream/include/`, not committed.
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
| binarytrees | a node struct with optional children; the middle depths in `parallel for`; memory is Fledge's regions, no pool |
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
of each other count as a tie.

<!-- results -->

Not measured yet: the machine is being used for the full benchmark run (see QUEUE.md).

<!-- /results -->
