# Fledge

A small compiled language designed for AI coding agents: quick to check, quick to build, easy to repair.

```
struct Item {
	name: str
	price: f64
}

fn total(items: [Item]) -> f64 {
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

`--release --native` builds for the processor of this machine only. `--release --emit-c out.c` also keeps the generated C. Long sorts, and in release builds long loops in `map`, `filter`, `sum` and the like, use all cores; the environment variable `FLEDGE_THREADS` sets the number of threads, and 1 turns this off. A few hot loops of the runtime and the standard modules (find, split and replace on texts, regex prefilters, base64 and hex) have hand-written vector code for ARM64 (NEON) and x86-64 (SSE2, AVX2 when the processor has it), chosen when the program starts; `FLEDGE_NO_ASM=1` runs the plain C instead.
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

Flagship: `bench/flagship` is logscope, one realistic program of about 750 lines written the usual way in Fledge
and in Rust (serde, regex, csv, rusqlite, rayon). It reads 290 MB of JSON-lines access logs, 77 MB of CSV
application logs and a SQLite table of users, and prints a JSON report (routes with latency percentiles, hours,
sessions, top users joined with their plans, timeouts, failed logins, slow queries); both print the same report
byte for byte. Fledge runs faster and builds 4 to 12 times faster, with a binary 3.8x smaller and 6% fewer tokens of source,
but it needs 2.5x the memory of Rust (2.0 GB against 0.8 GB; see the open problems there). Of 39 typical agent
mistakes put into both, one `fledge fix` repairs 17, one `cargo fix` 9, and the best of four Rust fix tools 17;
Fledge's messages are 30% smaller. Apple M3 Ultra, macOS 15.6, best of 5 under load ~50, 18 December 2026,
rustc 1.99.1 with `lto = "thin"`, `codegen-units = 1`. Seconds; details in [bench/flagship](bench/flagship/README.md):

<!-- chart: flagship-summary unit=" s" title="logscope (bench/flagship): Fledge and Rust" caption="M3 Ultra, macOS 15.6, 2026-12-18, load ~50, best of 5" -->
![logscope (bench/flagship): Fledge and Rust](bench/charts/flagship-summary.svg)

| | Fledge | Rust |
|---|---:|---:|
| run, all cores | 🟢 **0.726** | 🔴 1.27 |
| run, 1 thread | 🟢 **2.42** | 🔴 2.65 |
| check | 🟢 **0.0259** | 🔴 0.218 |
| release build, clean | 🟢 **0.921** | 🔴 10 |
| release build after a change of one function | 🟢 **0.485** | 🔴 6.02 |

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

Apple M3 Ultra, macOS 15.6, best of 5 runs (`python3 bench/run.py 5 --min`, other jobs running, load about 10), 18 December 2026; rustc 1.99, Apple clang 17. Run time in seconds:

<!-- chart: run-time-m3 unit=" s" title="Run time, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026" -->
![Run time, Apple M3 Ultra](bench/charts/run-time-m3.svg)

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.4** | 🟢 **0.401** | 🔴 0.986 | 0.74 | 0.699 | 0.7 | 0.937 | 0.548 |
| sieve, 50M | 0.15 | 0.149 | 🔴 0.179 | 0.162 | 0.157 | 0.156 | 0.158 | 🟢 **0.105** |
| matrix multiply, 800x800 | 0.077 | 0.0771 | 🔴 0.293 | 0.0773 | 0.0759 | 0.0768 | 0.152 | 🟢 **0.0324** |
| n-body, 5M steps | 0.123 | 0.122 | 🔴 0.206 | 0.129 | 0.125 | 0.125 | 🔴 0.202 | 🟢 **0.118** |
| collatz, 5M | 0.639 | 0.641 | 🔴 0.873 | 0.639 | 0.639 | 0.64 | 🔴 0.86 | 🟢 **0.417** |
| words | 0.158 | 0.157 | 0.21 | 🔴 0.237 | 🟢 **0.0832** | 0.184 | – | – |
| trees | 🟢 **0.0281** | 🟢 **0.0286** | 0.067 | 0.183 | 🔴 0.336 | 🔴 0.326 | – | – |
| sort | 🟢 **0.0585** | 0.0752 | 0.0755 | 0.282 | 🔴 0.355 | 0.237 | – | – |
| text | 🟢 **0.078** | 🟢 **0.0773** | 0.13 | 0.156 | 0.134 | 🔴 0.231 | – | – |
| pipeline | 🟢 **0.0124** | 0.0588 | 🔴 0.118 | 0.0474 | 0.0461 | 0.0672 | – | – |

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

## Benchmark index

Every table, with its own README:

- [bench/modules](bench/modules/README.md): every standard module against C, Rust and others, and the interpreters table
- [bench/shaders](bench/shaders/README.md): GPU shaders in Fledge against MSL, WGSL, GLSL and HLSL
- [bench/flagship](bench/flagship/README.md): logscope, a full program in Fledge and Rust
- [bench/threads](bench/threads/README.md): parallel loops, spawn, channels
- [bench/generics](bench/generics/README.md): generic code against hand-written code
- [bench/f32](bench/f32/README.md): f32 against f64

## Shaders

`fledge shader` turns Fledge into Metal Shading Language or SPIR-V. Five classic shaders were written in Fledge and by hand in MSL, WGSL, GLSL and HLSL, and run on Metal on the same inputs (Apple M3 Ultra). Every result matches the hand-written MSL. Full tables, method and the remaining charts: [bench/shaders](bench/shaders/README.md).

### GPU time, ms

![shaders: GPU time, ms](bench/charts/shaders-gpu-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **0.342** | 🔴 0.655 | 🟢 **0.343** | 🔴 0.661 | 🟢 **0.341** | 🟢 **0.344** |
| mandel | 🟢 **0.331** | 🔴 0.485 | 🟢 **0.331** | 🔴 0.489 | 🟢 **0.339** | 0.342 |
| pbr | 🟢 **0.0432** | 🔴 0.0558 | 🟢 **0.0437** | 🟢 **0.0437** | 🟢 **0.0434** | 🟢 **0.0431** |
| reduce | 🟢 **0.118** | 0.128 | 0.124 | 0.133 | 0.127 | 🔴 0.139 |
| particles | 0.378 | 0.374 | 0.378 | 0.373 | 0.375 | 0.379 |

### compile time, ms

![shaders: compile time, ms](bench/charts/shaders-compile-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **5.1** | 5.4 | 🔴 108.9 | 5.8 | 72.0 | 22.5 |
| mandel | 6.5 | 🟢 **6.0** | 32.4 | 6.4 | 🔴 70.6 | 22.8 |
| pbr | 🟢 **5.6** | 6.1 | 36.1 | 6.4 | 🔴 148.3 | 51.9 |
| reduce | 8.5 | 🟢 **7.6** | 41.9 | 8.7 | 🔴 81.2 | 26.4 |
| particles | 🟢 **6.6** | 8.4 | 41.4 | 8.2 | 🔴 83.6 | 29.7 |

### source, tokens (o200k_base)

![shaders: source, tokens (o200k_base)](bench/charts/shaders-tokens.svg)

| | fledge | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|
| blur | 🟢 **219** | 257 | 🔴 283 | 260 | 259 |
| mandel | 🟢 **221** | 237 | 🔴 277 | 244 | 🟢 **219** |
| pbr | 719 | 🔴 758 | 🔴 771 | 692 | 🟢 **671** |
| reduce | 🟢 **113** | 134 | 🔴 172 | 145 | 126 |
| particles | 🟢 **178** | 204 | 🔴 227 | 191 | 🟢 **180** |

Fledge generates the MSL a person would write, so it runs as fast as the hand-written shader; WGSL loses in blur and mandel because naga adds a loop counter that survives SPIR-V to MSL. Compile time is one call of each compiler; for MSL that is `xcrun metal -c`, which also optimizes to AIR, so it is not the same work. Fledge loses on tokens only in `pbr`, where HLSL's `cbuffer` fields are global names. Slang and rust-gpu are not measured yet.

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
median of 20). Other agents were running, with a load of 12-24; words to pipeline and start-up were measured
again when the load had fallen from 60 back to 15-20. Node.js 22.23, Bun 1.4.5, Deno 2.9.9, PHP 8.6.1,
CPython 3.15.2, PyPy 8.1.1 (Python 3.12), Ruby 4.0.10 (arm64, Homebrew) with YJIT, Lua 5.4.9, LuaJIT 2.1.
Fledge interp is the bytecode interpreter. Run time in seconds:

<!-- chart: scripting-run-time unit=" s" title="Run time from source" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 15-20" -->
![Run time from source](bench/charts/scripting-run-time.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.4 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 🟢 **1.02** | 4.7 | 1.75 | 1.18 | 1.93 | 8.29 | 5.53 | 🔴 16.6 | 5.78 | 3.23 | 13.5 | 1.31 |
| sieve | 🟢 **0.203** | 0.66 | 0.278 | 0.23 | 0.253 | 1.88 | 1.11 | 🔴 8.54 | 0.318 | 4.33 | 2.53 | 0.498 |
| matmul | 🟢 **0.303** | 3.6 | 0.582 | 0.399 | 0.51 | 6.33 | 5.37 | 🔴 63.6 | 0.871 | 12.8 | 17.5 | 0.686 |
| nbody | 🟢 **0.223** | 2.25 | 0.353 | 0.334 | 0.354 | 7.15 | 3.15 | 🔴 13.2 | 1.66 | 11.4 | 11.5 | 0.457 |
| collatz | 🟢 **0.943** | 4.77 | 10.9 | 2.22 | 3.01 | 5.75 | 3.54 | 🔴 85.4 | 1.87 | 3.77 | 29.5 | 3.59 |
| words | 🟢 **0.237** | 0.435 | 0.848 | 0.568 | 0.84 | 0.691 | 0.455 | 1.86 | 0.729 | 🔴 3.75 | 1.83 | 0.805 |
| trees | 🟢 **0.0734** | 0.231 | 0.163 | 0.185 | 0.16 | 0.85 | 0.688 | 2.35 | 0.536 | 0.903 | 🔴 2.6 | 0.677 |
| sort | 🟢 **0.0857** | 0.143 | 2.08 | 1.78 | 1.96 | 4.33 | 3.8 | 3.95 | 2.7 | 🔴 7.1 | 5.9 | 3.33 |
| text | 🟢 **0.151** | 0.232 | 0.649 | 0.541 | 0.61 | 0.356 | 0.292 | 0.803 | 0.318 | 1.03 | 🔴 2.53 | 2.05 |
| pipeline | 🟢 **0.128** | 0.627 | 3.74 | 0.617 | 2.16 | 🔴 5.53 | 5.27 | 2.65 | 0.377 | 4.26 | 2.19 | 0.213 |

Start-up, a program that prints hello, in milliseconds:

<!-- chart: scripting-startup unit=" ms" title="Start-up: hello world" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 15-20" -->
![Start-up: hello world](bench/charts/scripting-startup.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.4 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello world | 3.58 | 3.42 | 39.8 | 7.8 | 14.3 | 🔴 52.9 | 🔴 53 | 16.3 | 34.9 | 39.7 | 2.69 | 🟢 **2.51** |

Peak memory in MB:

<!-- chart: scripting-memory unit=" MB" title="Peak memory, run from source" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 15-20" -->
![Peak memory, run from source](bench/charts/scripting-memory.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.4 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 4.7 | 3.17 | 38.6 | 22.9 | 36.2 | 25.7 | 26.9 | 10.4 | 🔴 82.3 | 16.5 | 🟢 **1.5** | 1.67 |
| sieve | 52.6 | 🟢 **50.9** | 88.4 | 72.6 | 86.7 | 73.6 | 74.3 | 58.5 | 85.9 | 398 | 🔴 1.61e+03 | 514 |
| matmul | 19.8 | 🟢 **17.9** | 58.5 | 54.2 | 56.7 | 57.7 | 58.7 | 🔴 84 | 53.3 | 31.3 | 77.8 | 26 |
| nbody | 5.31 | 3.48 | 🔴 43.2 | 26.9 | 41.8 | 26.2 | 27.4 | 11.3 | 40.7 | 17.1 | 🟢 **1.47** | 1.7 |
| collatz | 5 | 3.2 | 🔴 39.9 | 24.6 | 37.8 | 25.7 | 27 | 10.6 | 38 | 16.9 | 🟢 **1.52** | 1.62 |
| words | 183 | 181 | 395 | 🔴 622 | 367 | 360 | 339 | 361 | 470 | 356 | 109 | 🟢 **68.4** |
| trees | 13.1 | 🟢 **11.5** | 🔴 245 | 151 | 148 | 71 | 72 | 40.7 | 194 | 40.5 | 101 | 176 |
| sort | 🟢 **102** | 🟢 **101** | 228 | 219 | 238 | 242 | 243 | 283 | 🔴 332 | 200 | 232 | 213 |
| text | 259 | 258 | 🔴 454 | 403 | 438 | 178 | 🟢 **172** | 262 | 334 | 237 | 275 | 267 |
| pipeline | 265 | 263 | 665 | 585 | 🔴 689 | 526 | 526 | 210 | 76.8 | 186 | 186 | 🟢 **65.7** |
| hello world | 4.42 | 3.11 | 🔴 35.9 | 17.4 | 30 | 25.7 | 26.4 | 10.4 | 🔴 35.4 | 16.3 | 🟢 **1.39** | 🟢 **1.39** |


`fledge run` is the fastest on every program, and starts in 3.6 ms, close to Lua, although it checks and compiles
first. The interpreter is faster than CPython, PHP without its JIT and Lua 5.4 on every program; on programs that
spend their time in the runtime (sort, text) it stays close to the JIT and ahead of the others, while on
calls and loops (fib, collatz) JITs such as LuaJIT, Bun and YJIT win.

## Status

Version 0.5, experimental. Memory is freed by regions the compiler finds (loop rounds, also those that keep values in older data, and functions), without a collector or pauses; see spec/memory.md.
