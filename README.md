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
`build` uses the C compiler of the system to link and, with `--release`, to optimise. Tested on Linux x86-64 and macOS arm64.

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

Apple M3 Ultra, macOS 15.6, median of 5 runs (`python3 bench/run.py 5`, other jobs running, load about 14), 18 December 2026; rustc 1.99, Apple clang 17. Run time in seconds:

<!-- chart: run-time-m3 unit=" s" title="Run time, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026" -->
![Run time, Apple M3 Ultra](bench/charts/run-time-m3.svg)

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.419** | 🟢 **0.416** | 🔴 1.03 | 0.78 | 0.735 | 0.743 | 0.984 | 0.592 |
| sieve, 50M | 0.179 | 0.18 | 🔴 0.219 | 0.19 | 0.195 | 0.194 | 0.185 | 🟢 **0.136** |
| matrix multiply, 800x800 | 0.0798 | 0.0795 | 🔴 0.302 | 0.0798 | 0.0779 | 0.0801 | 0.158 | 🟢 **0.0376** |
| n-body, 5M steps | 0.131 | 0.127 | 🔴 0.217 | 0.136 | 0.13 | 0.129 | 0.21 | 🟢 **0.122** |
| collatz, 5M | 0.662 | 0.666 | 🔴 0.914 | 0.67 | 0.661 | 0.662 | 🔴 0.899 | 🟢 **0.435** |
| words | 0.175 | 0.177 | 0.217 | 🔴 0.261 | 🟢 **0.0894** | 0.202 | – | – |
| trees | 🟢 **0.0291** | 🟢 **0.0291** | 0.0652 | 0.19 | 🔴 0.351 | 0.338 | – | – |
| sort | 🟢 **0.0593** | 0.0863 | 0.0815 | 0.312 | 🔴 0.368 | 0.245 | – | – |
| text | 0.105 | 🟢 **0.101** | 0.15 | 0.169 | 0.143 | 🔴 0.25 | – | – |
| pipeline | 🟢 **0.0137** | 0.0611 | 🔴 0.126 | 0.0502 | 0.0481 | 0.0699 | – | – |

n-body was 0.166 s in release builds before two changes: struct literals of one array literal now share one block, and a loop keeps the fields it changes of one struct in C locals, after checking that no other variable holds the same struct (see src/cache.rs).
Fledge fast (`fledge build` without `--release`) has no unrolling or vector instructions, so matmul and fib stay behind there.

ASM x86 and ASM ARM are plain hand-written assembly: one step of the source at a time, values kept in memory, no unrolling or vector instructions.
So they lose to compilers, which turn the second call of fib into a loop, use NEON or SSE for matmul, keep the bodies of n-body in registers and schedule the loops.
ASM ARM opt (`bench/*/*.arm64.opt.s`) does these things by hand and more (a 4x8 register block in matmul, all trailing halvings at once in collatz, counting the last primes 16 bytes at a time), and is then the fastest.

Size of the source code in tokens, without comments (`node bench/tokens.cjs`, tokenizer o200k_base):

<!-- chart: tokens title="Size of the source in tokens" caption="tokenizer o200k_base" -->
![Size of the source in tokens](bench/charts/tokens.svg)

| | Fledge | Rust | C | C++ | ASM x86 |
|---|---:|---:|---:|---:|---:|
| collatz | 🟢 **122** | 144 | 152 | 148 | 🔴 279 |
| fib | 🟢 **50** | 55 | 66 | 67 | 🔴 225 |
| matmul | 🟢 **184** | 207 | 243 | 217 | 🔴 869 |
| nbody | 🟢 **905** | 🟢 **904** | 🟢 **899** | 🟢 **897** | 🔴 1573 |
| pipeline | 🟢 **93** | 127 | 🔴 187 | 160 | – |
| sieve | 🟢 **97** | 128 | 139 | 134 | 🔴 254 |
| sort | 🟢 **203** | 222 | 🔴 441 | 283 | – |
| text | 🟢 **205** | 238 | 🔴 542 | 489 | – |
| trees | 🟢 **214** | 221 | 🔴 317 | 267 | – |
| words | 🟢 **265** | 303 | 🔴 889 | 410 | – |
| **total** | 🟢 **2338** | 2549 | 🔴 3875 | 3072 | – |

Ten small programs do not describe a language; treat these numbers as a first look.

## Fledge as a scripting language

`fledge run file.fdg` checks the program, makes machine code in memory with Cranelift and runs it: there is no
build step, as with `node file.js` or `python3 file.py`. `fledge run --interpret file.fdg` runs it without making
machine code. Here both run the ten programs above from source, next to the usual scripting runtimes; the times
include start-up and, for Fledge, checking and compiling. These runtimes are not in the tables above, which are
for compiled programs.

The programs are the same ten, written as usual in each language with its standard library (bench/NAME/NAME.js,
.php, .py, .rb, .lua); every version prints the same. One .js runs on Node.js, Bun and Deno, one .py on CPython
and PyPy, one .lua on Lua 5.4 and LuaJIT. `python3 bench/run.py --scripting` measures them; runtimes that are not
installed are left out.

Where the comparison is not like for like:

- LuaJIT has no integers, only 64-bit floats, and no bit operators or `//`. So the .lua files halve with `/`
  in collatz and split the multiplier of the random numbers in two (words, sort, text), which is exact in both.
- JavaScript numbers are floats too: words, sort and text compute the random numbers with `Math.imul`, and
  collatz uses `%` and `/`, which is slow in Node.js once the numbers pass 2^31.
- Ruby's `sort_by` and Lua's `table.sort` are not stable, so sort keeps equal keys in order with their position.
- PHP runs with opcache on and `memory_limit=-1`; "PHP JIT" adds `opcache.jit=tracing`.
- Fledge checks int overflow; the others do not (Python, Ruby and PHP switch to big or float numbers).

Apple M3 Ultra, macOS 15.6, 18 December 2026, `python3 bench/run.py --scripting` (median of 5 runs, start-up
median of 20). Other agents were running: the load was 15.7 at the start and 16-24 (19 on average) during the
run. Node.js 22.23, Bun 1.4.5, Deno 2.9.9, PHP 8.6.1, CPython 3.15.2, PyPy 8.1.1 (Python 3.12), Ruby 4.0.10
(arm64, Homebrew) with YJIT, Lua 5.4.9, LuaJIT 2.1. Run time in seconds:

<!-- chart: scripting-run-time unit=" s" title="Run time from source" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 16-24" -->
![Run time from source](bench/charts/scripting-run-time.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.4 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 🟢 **1.03** | 13.1 | 1.75 | 1.15 | 1.93 | 8.32 | 5.54 | 🔴 16.7 | 5.64 | 3.23 | 13.6 | 1.31 |
| sieve | 🟢 **0.201** | 1.09 | 0.313 | 0.224 | 0.251 | 1.86 | 1.11 | 🔴 8.3 | 0.31 | 4.31 | 2.6 | 0.5 |
| matmul | 🟢 **0.312** | 4.94 | 0.598 | 0.404 | 0.515 | 6.5 | 5.54 | 🔴 64.3 | 0.921 | 12 | 18 | 0.696 |
| nbody | 🟢 **0.215** | 4.62 | 0.369 | 0.341 | 0.354 | 7.19 | 2.75 | 🔴 13 | 1.61 | 11.5 | 11.5 | 0.451 |
| collatz | 🟢 **0.89** | 12.1 | 10.2 | 2.14 | 2.85 | 5.51 | 3.48 | 🔴 78.4 | 1.77 | 3.13 | 24 | 3.19 |
| words | 🟢 **0.226** | 0.692 | 0.93 | 0.542 | 0.8 | 0.692 | 0.447 | 1.87 | 0.689 | 🔴 3.65 | 1.79 | 0.791 |
| trees | 🟢 **0.0786** | 0.549 | 0.194 | 0.192 | 0.164 | 0.885 | 0.721 | 🔴 2.62 | 0.561 | 0.921 | 🔴 2.62 | 0.7 |
| sort | 🟢 **0.0899** | 0.165 | 2.03 | 1.79 | 1.97 | 4.47 | 3.76 | 4.05 | 2.79 | 🔴 7.08 | 5.7 | 3.07 |
| text | 🟢 **0.148** | 0.233 | 0.672 | 0.544 | 0.597 | 0.338 | 0.293 | 0.791 | 0.313 | 1.04 | 🔴 2.58 | 2.03 |
| pipeline | 🟢 **0.13** | 0.641 | 3.73 | 0.594 | 2.12 | 🔴 5.49 | 5.24 | 2.68 | 0.375 | 4.3 | 2.21 | 0.212 |

Start-up, a program that prints hello, in milliseconds:

<!-- chart: scripting-startup unit=" ms" title="Start-up: hello world" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 16-24" -->
![Start-up: hello world](bench/charts/scripting-startup.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.4 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello world | 3.26 | 3.03 | 🔴 55.1 | 7.79 | 13.6 | 52.2 | 52.7 | 16.6 | 34 | 38.6 | 2.59 | 🟢 **2.34** |

Peak memory in MB:

<!-- chart: scripting-memory unit=" MB" title="Peak memory, run from source" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 16-24" -->
![Peak memory, run from source](bench/charts/scripting-memory.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.4 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 4.34 | 2.92 | 36.9 | 22.8 | 36.8 | 25.8 | 26.7 | 10.4 | 🔴 83.2 | 16.7 | 🟢 **1.47** | 1.69 |
| sieve | 🟢 **52.2** | 🟢 **50.7** | 86.1 | 72.7 | 86.5 | 73.5 | 74.5 | 58.2 | 86 | 398 | 🔴 1.88e+03 | 514 |
| matmul | 19.4 | 🟢 **17.7** | 55.1 | 54.4 | 57.2 | 57.8 | 58.6 | 🔴 84.1 | 53.4 | 31.8 | 77.8 | 26 |
| nbody | 4.86 | 3.17 | 🔴 41.3 | 26.8 | 🔴 41.8 | 26 | 27.4 | 11.4 | 40.5 | 16.5 | 🟢 **1.47** | 1.7 |
| collatz | 4.55 | 2.92 | 36.9 | 24.6 | 🔴 37.6 | 25.8 | 26.8 | 10.5 | 🔴 38.1 | 16.8 | 🟢 **1.59** | 🟢 **1.62** |
| words | 182 | 181 | 415 | 🔴 620 | 366 | 360 | 339 | 362 | 467 | 356 | 109 | 🟢 **68.4** |
| trees | 12.7 | 🟢 **11.8** | 80.2 | 130 | 134 | 71.1 | 72 | 40.9 | 🔴 197 | 40.6 | 103 | 168 |
| sort | 🟢 **102** | 🟢 **100** | 185 | 216 | 238 | 242 | 243 | 284 | 🔴 333 | 200 | 232 | 213 |
| text | 259 | 257 | 🔴 424 | 405 | 🔴 432 | 178 | 🟢 **172** | 262 | 327 | 235 | 275 | 267 |
| pipeline | 264 | 263 | 599 | 592 | 🔴 689 | 525 | 526 | 210 | 76.9 | 171 | 202 | 🟢 **65.7** |
| hello world | 4.03 | 2.84 | 33.9 | 17.5 | 30 | 25.7 | 26.3 | 10.4 | 🔴 35.3 | 16.1 | 🟢 **1.39** | 🟢 **1.39** |


`fledge run` is the fastest on every program, and starts in 3 ms, close to Lua, although it checks and compiles
first. The interpreter is as fast as Lua 5.4 on calls (fib) and faster than CPython on every program; on programs
that spend their time in the runtime (sort, text) it stays close to the JIT and ahead of all others.

## Status

Version 0.5, experimental. Memory is freed only where the compiler sees that it is safe, else at exit.
