# Fledge

A small compiled language designed for AI coding agents: quick to check, quick to build, easy to repair.

```
struct Item {
	name: str
	price: float
}

fn total(items: [Item]) -> float {
	var sum = 0.0
	for i in 0..len(items) {
		sum += items[i].price
	}
	return sum
}

test "total adds prices" {
	assert total([Item { name: "tea", price: 1.5 }]) == 1.5
}
```

- **The whole language fits in one prompt.** `fledge spec` prints [SPEC.md](SPEC.md).
- **Errors are JSON with ready fixes.** `fledge fix` applies them, including habits from other languages such as `let mut`, `;`, `i32` or a missing `return`.
- **Sized numbers.** `int` has 32 bits and stops on overflow instead of giving a wrong result; `long`, `u64`, `i128` and `u128` are there for more, and arrays and structs can store `u8` to `f32`.
- **Two backends.** Cranelift for instant runs and tests, C through clang or gcc for optimised builds.
- **Programs of several files.** `fledge outline` prints the headers of a file, so an agent can use it without reading all of it.
- **Standard modules and C.** `use NAME` gives a module built into the compiler, `fledge spec NAME` its page. `extern fn` calls C libraries directly (`fledge spec c`); see std/README.md for adding a module.
- **Tests are part of the language.** A failed `assert` reports both values.

## Use

Building Fledge from source needs Rust and a C compiler. Running programs (`check`, `fix`, `test`, `run`) needs nothing else;
`build` uses the C compiler of the system to link and, with `--release`, to optimise. Tested on Linux x86-64 and arm64, macOS arm64
and Windows x64 (CI: .github/workflows/ci.yml).

Windows: Fledge uses MinGW-w64 gcc (MSYS2, winlibs, or the one on GitHub runners) for C, and Rust's GNU toolchain:
`rustup default stable-x86_64-pc-windows-gnu`, with gcc on PATH. Builds write NAME.exe. The tests run in Git Bash.
Differences: `/dev/null` means NUL; arguments and paths are UTF-8 (Windows cannot pass bytes that are not).

```
cargo build --release
target/release/fledge test tests/ok/language.fdg
target/release/fledge build --release bench/nbody/nbody.fdg -o nbody
```

`--release --native` builds for the processor of this machine only. `--release --emit-c out.c` also keeps the generated C. Long sorts, and in release builds long loops in `map`, `filter`, `sum` and the like, use all cores; the environment variable `FLEDGE_THREADS` sets the number of threads, and 1 turns this off.
`build --release` compiles its C in parts on all cores and keeps the object files in `~/Library/Caches/fledge` (macOS) or `$XDG_CACHE_HOME/fledge`, so building again after a small change is quick; `FLEDGE_CACHE` sets another folder, `FLEDGE_CACHE=off` keeps nothing.

## Benchmarks

Ten small programs, each written as usual in its language with the standard library: five that only compute, and five that count words, build trees, sort records, take text apart and filter numbers.
`python3 bench/run.py` prints run time, peak memory, size of the program and build time, and checks that all versions print the same answer. It takes medians of 7 runs, builds everything with -O3 (or with `--native` for this machine in every language), and shows the faster of clang and gcc for C.

Where the comparison is not like for like:

- Only Fledge checks for int overflow here; Rust does so only in debug builds.
- Fledge may use several cores (sort, pipeline); the others do as they are written. The column with one thread shows Fledge without that.
- fib: Fledge puts small recursive functions into themselves a few times. Then the C compiler sees equal calls and computes them once, so this measures the optimiser more than the cost of a call.
- trees: C, C++ and Rust free every node by itself. Fledge frees everything a loop round made at once.
- words and text: C reads and writes one buffer, the others make a text per word or cell.

**The numbers below are older than the last changes to Fledge and cover only the first five programs; new ones for all ten, with memory and size, will follow.**
Median of 7 runs on a 2-core Intel Xeon at 2.1 GHz; rustc 1.97 (LLVM 22), clang 18, NASM 2.16.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Lower is better. `python3 bench/marks.py README.md && python3 bench/charts.py README.md` redraws marks and charts.

Run time in seconds:

<!-- chart: run-time-xeon unit=" s" title="Run time, 2-core Intel Xeon" caption="Intel Xeon 2.1 GHz, Linux, older Fledge" -->
![Run time, 2-core Intel Xeon](bench/charts/run-time-xeon.svg)

| | Fledge release | Fledge fast | Rust | C | C++ | ASM x86 |
|---|---:|---:|---:|---:|---:|---:|
| fib(42) | 1.64 | 🔴 1.77 | 1.12 | 🟢 **1.02** | 1.11 | 1.54 |
| sieve, 50M | 🟢 **0.29** | 0.32 | 🔴 0.36 | 0.31 | 0.30 | 0.34 |
| matrix multiply, 800x800 | 0.19 | 🔴 0.49 | 0.18 | 0.19 | 🟢 **0.17** | 0.20 |
| n-body, 5M steps | 🔴 0.40 | 0.33 | 🟢 **0.27** | 0.35 | 0.35 | 0.30 |
| collatz, 5M | 🟢 **1.01** | 🔴 1.40 | 1.06 | 🟢 **0.99** | 🟢 **1.02** | 🟢 **1.01** |

Build time of a larger program: `bench/big` is minidb, a small in-memory database (tables of structs, CSV loading,
hash indexes, a lexer and parser for a query language, joins, grouping, sorting, a text report) of about 3,000 lines
in 9 files, written the same way in every language; all four print the same 363 lines.
`python3 bench/run.py 7 --build-time` measures it. C and C++ compile their files at the same time, as `make -j` would, then link.
Fledge cuts its C into units of about 20 KB, compiles them at the same time and keeps the object files in a cache
(`~/Library/Caches/fledge` on macOS, `$XDG_CACHE_HOME/fledge` elsewhere; `FLEDGE_CACHE=off` turns it off):
"optimised build" starts with an empty cache, "nothing changed" builds again with a full one, and "a change in one file"
adds a function to one file (rustc with `-Cincremental` in the last two rows).
Before this, Fledge compiled one C file and needed 1,120 ms for the optimised build.
Apple M3 Ultra, macOS 15.6, median of 7 runs, other jobs running (load 10 to 20), 18 December 2026; rustc 1.99.1, Apple clang 17. Milliseconds:

<!-- chart: build-time-m3 unit=" ms" title="Build time of bench/big (minidb, 3,000 lines)" caption="M3 Ultra, macOS 15.6, December 2026" -->
![Build time of bench/big (minidb, 3,000 lines)](bench/charts/build-time-m3.svg)

| | Fledge | Rust | C | C++ |
|---|---:|---:|---:|---:|
| check only | 🟢 **7.09** | 118 | 51.7 | 🔴 373 |
| debug build | 🟢 **51.4** | 271 | 98.1 | 🔴 527 |
| optimised build | 321 | 686 | 🟢 **171** | 🔴 953 |
| optimised build again, nothing changed | 🟢 **78.9** | 🔴 169 | – | – |
| optimised build after a change in one file | 277 | 179 | 🟢 **113** | 🔴 582 |
| run time of the optimised program | 🟢 **360** | 🔴 923 | 555 | 630 |

The generated program of 2,000 functions used before is gone: clang computed most of it while compiling, so it measured little real work.

Apple M3 Ultra, macOS 15.6, median of 5 runs (`python3 bench/run.py 5`, other jobs running, load about 14 to 20), 18 December 2026; rustc 1.99, Apple clang 17. Fledge rows for words and text are from the run after regions. Run time in seconds:

<!-- chart: run-time-m3 unit=" s" title="Run time, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026" -->
![Run time, Apple M3 Ultra](bench/charts/run-time-m3.svg)

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.419** | 🟢 **0.416** | 🔴 1.03 | 0.78 | 0.735 | 0.743 | 0.984 | 0.592 |
| sieve, 50M | 0.179 | 0.18 | 🔴 0.219 | 0.19 | 0.195 | 0.194 | 0.185 | 🟢 **0.136** |
| matrix multiply, 800x800 | 0.0798 | 0.0795 | 🔴 0.302 | 0.0798 | 0.0779 | 0.0801 | 0.158 | 🟢 **0.0376** |
| n-body, 5M steps | 0.131 | 0.127 | 🔴 0.217 | 0.136 | 0.13 | 0.129 | 0.21 | 🟢 **0.122** |
| collatz, 5M | 0.662 | 0.666 | 🔴 0.914 | 0.67 | 0.661 | 0.662 | 🔴 0.899 | 🟢 **0.435** |
| words | 0.17 | 0.167 | 0.217 | 🔴 0.261 | 🟢 **0.0894** | 0.202 | – | – |
| trees | 🟢 **0.0291** | 🟢 **0.0291** | 0.0652 | 0.19 | 🔴 0.351 | 0.338 | – | – |
| sort | 🟢 **0.0593** | 0.0863 | 0.0815 | 0.312 | 🔴 0.368 | 0.245 | – | – |
| text | 🟢 **0.081** | 🟢 **0.0815** | 0.15 | 0.169 | 0.143 | 🔴 0.25 | – | – |
| pipeline | 🟢 **0.0137** | 0.0611 | 🔴 0.126 | 0.0502 | 0.0481 | 0.0699 | – | – |

Peak memory in MB, same runs. "before regions" is Fledge release just before loops that store into older data
got their own arena for each round (spec/memory.md): words and text now free each round's words and cells.

<!-- chart: memory-m3 unit=" MB" title="Peak memory, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026" -->
![Peak memory, Apple M3 Ultra](bench/charts/memory-m3.svg)

| | Fledge release | Fledge release, before regions | Fledge fast | Rust | C | C++ |
|---|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **1.19** | 🟢 **1.16** | 🟢 **1.17** | 🔴 1.38 | 🟢 **1.16** | 🟢 **1.17** |
| sieve, 50M | 48.9 | 48.9 | 48.9 | 49.1 | 48.9 | 48.9 |
| matrix multiply, 800x800 | 15.9 | 15.9 | 15.9 | 16.1 | 15.9 | 15.9 |
| n-body, 5M steps | 1.23 | 1.2 | 1.23 | 🔴 1.39 | 🟢 **1.16** | 🟢 **1.17** |
| collatz, 5M | 🟢 **1.19** | 🟢 **1.16** | 🟢 **1.17** | 🔴 1.39 | 🟢 **1.16** | 🟢 **1.17** |
| words | 110 | 🔴 179 | 110 | 🔴 180 | 🟢 **25** | 🔴 181 |
| trees | 🟢 **9.23** | 🟢 **9.2** | 🟢 **9.22** | 11.5 | 13.8 | 🔴 16 |
| sort | 83.3 | 83.4 | 🔴 98.6 | 71.8 | 🟢 **24.1** | 94.3 |
| text | 105 | 🔴 202 | 157 | 81.1 | 🟢 **44** | 112 |
| pipeline | 21.2 | 21.2 | 🔴 57.7 | 🟢 **20.5** | 🟢 **20.2** | 🟢 **20.3** |

n-body was 0.166 s in release builds before two changes: struct literals of one array literal now share one block, and a loop keeps the fields it changes of one struct in C locals, after checking that no other variable holds the same struct (see src/cache.rs).
Fledge fast (`fledge build` without `--release`) has no unrolling or vector instructions, so matmul and fib stay behind there.

ASM x86 and ASM ARM are plain hand-written assembly: one step of the source at a time, values kept in memory, no unrolling or vector instructions.
So they lose to compilers, which turn the second call of fib into a loop, use NEON or SSE for matmul, keep the bodies of n-body in registers and schedule the loops.
ASM ARM opt (`bench/*/*.arm64.opt.s`) does these things by hand and more (a 4x8 register block in matmul, all trailing halvings at once in collatz, counting the last primes 16 bytes at a time), and is then the fastest.

Size of the source code in tokens, without comments, Fledge indented with tabs by `fledge fmt` (`node bench/tokens.cjs`, tokenizer o200k_base):

<!-- chart: tokens title="Size of the source in tokens" caption="tokenizer o200k_base" -->
![Size of the source in tokens](bench/charts/tokens.svg)

| | Fledge | Rust | C | C++ | ASM x86 |
|---|---:|---:|---:|---:|---:|
| collatz | 🟢 **123** | 144 | 152 | 148 | 🔴 279 |
| fib | 🟢 **47** | 55 | 66 | 67 | 🔴 225 |
| matmul | 🟢 **177** | 207 | 243 | 217 | 🔴 869 |
| nbody | 🟢 **901** | 🟢 **904** | 🟢 **899** | 🟢 **897** | 🔴 1573 |
| pipeline | 🟢 **89** | 127 | 🔴 187 | 160 | – |
| sieve | 🟢 **95** | 128 | 139 | 134 | 🔴 254 |
| sort | 🟢 **190** | 222 | 🔴 441 | 283 | – |
| text | 🟢 **196** | 238 | 🔴 542 | 489 | – |
| trees | 🟢 **207** | 221 | 🔴 317 | 267 | – |
| words | 🟢 **254** | 303 | 🔴 889 | 410 | – |
| **total** | 🟢 **2279** | 2549 | 🔴 3875 | 3072 | – |

Ten small programs do not describe a language; treat these numbers as a first look.

## Status

Version 0.5, experimental. Memory is freed by regions the compiler finds (loop rounds, also those that keep values in older data, and functions), without a collector or pauses; see spec/memory.md.
