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
byte for byte. Fledge runs faster and builds 4 to 14 times faster, with a binary 3.8x smaller and 6% fewer tokens of source,
but it needs 2.5x the memory of Rust (2.0 GB against 0.8 GB; see the open problems there). Of 39 typical agent
mistakes put into both, one `fledge fix` repairs 17, one `cargo fix` 9, and the best of four Rust fix tools 17;
Fledge's messages are 30% smaller. Apple M3 Ultra, macOS 15.6, best of 5 under load ~26, 18 December 2026,
rustc 1.99.1 with `lto = "thin"`, `codegen-units = 1`. Seconds; details in [bench/flagship](bench/flagship/README.md):

<!-- chart: flagship-summary unit=" s" title="logscope (bench/flagship): Fledge and Rust" caption="M3 Ultra, macOS 15.6, 2026-12-18, load ~26, best of 5" -->
![logscope (bench/flagship): Fledge and Rust](bench/charts/flagship-summary.svg)

| | Fledge | Rust |
|---|---:|---:|
| run, all cores | 🟢 **0.647** | 🔴 1.06 |
| run, 1 thread | 🟢 **2.03** | 🔴 2.1 |
| check | 🟢 **0.0161** | 🔴 0.176 |
| release build, clean | 🟢 **0.916** | 🔴 9.95 |
| release build after a change of one function | 🟢 **0.36** | 🔴 5.18 |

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
![Build time of bench/big (minidb, 3,000 lines)](bench/charts/build-time-m3.svg)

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
![Build time of minidb against C#, Java, Kotlin, Go, Swift, Zig](bench/charts/langs-build-time-m3.svg)

| | Fledge | Rust | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| check only | 🟢 **10.6** | 120 | 751 | – | 674 | – | 117 | 🔴 782 | 285 |
| debug build | 🟢 **63.3** | 287 | 682 | – | 727 | 🔴 7850 | 371 | 1580 | 4330 |
| optimised build | 🟢 **418** | 686 | 965 | 3810 | 1640 | 12500 | 527 | 9820 | 🔴 19400 |
| optimised build again, nothing changed | 🟢 **80.8** | 177 | 637 | 🔴 1420 | – | – | 273 | – | 200 |
| optimised build after a change in one file | 398 | 🟢 **204** | 832 | 3850 | 1170 | 4980 | 390 | 5160 | 🔴 11500 |
| run time of the optimised program | 🟢 **364** | 917 | 1140 | 799 | 1500 | 🔴 1780 | 1170 | 1680 | 425 |

The generated program of 2,000 functions used before is gone: clang computed most of it while compiling, so it measured little real work.

Apple M3 Ultra, macOS 15.6, best of 5 runs (`python3 bench/run.py 5 --min PROGRAM`, one program per call, other jobs running, load 14-31), 18 December 2026, all branches merged; rustc 1.99.1, Apple clang 17. Run time in seconds:

<!-- chart: run-time-m3 unit=" s" title="Run time, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5" -->
![Run time, Apple M3 Ultra](bench/charts/run-time-m3.svg)

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.393** | 🟢 **0.39** | 🔴 0.992 | 0.744 | 0.702 | 0.703 | 0.946 | 0.558 |
| sieve, 50M | 0.157 | 0.157 | 🔴 0.188 | 0.172 | 0.164 | 0.168 | 0.169 | 🟢 **0.118** |
| matrix multiply, 800x800 | 0.0792 | 0.078 | 🔴 0.298 | 0.0793 | 0.0775 | 0.0796 | 0.157 | 🟢 **0.0333** |
| n-body, 5M steps | 0.123 | 0.124 | 🔴 0.21 | 0.132 | 0.126 | 0.127 | 🔴 0.206 | 🟢 **0.119** |
| collatz, 5M | 0.659 | 0.65 | 🔴 0.9 | 0.662 | 0.653 | 0.659 | 🔴 0.89 | 🟢 **0.425** |
| words | 0.17 | 0.172 | 0.228 | 🔴 0.272 | 🟢 **0.0882** | 0.204 | – | – |
| trees | 🟢 **0.0293** | 🟢 **0.0286** | 0.0703 | 0.186 | 🔴 0.348 | 0.335 | – | – |
| sort | 🟢 **0.0582** | 0.0876 | 0.0822 | 0.294 | 🔴 0.368 | 0.237 | – | – |
| text | 🟢 **0.105** | 🟢 **0.105** | 0.166 | 0.174 | 0.142 | 🔴 0.264 | – | – |
| pipeline | 🟢 **0.0135** | 0.0597 | 🔴 0.121 | 0.0492 | 0.0474 | 0.0705 | – | – |

Peak memory in MB, same runs. Before loops that store into older data got their own arena for each round
(spec/memory.md), Fledge release needed 179 MB for words and 202 MB for text; now each round's words and cells are freed.

<!-- chart: memory-m3 unit=" MB" title="Peak memory, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5" -->
![Peak memory, Apple M3 Ultra](bench/charts/memory-m3.svg)

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 1.19 | 1.19 | 1.19 | 🔴 1.38 | 1.16 | 1.17 | 🟢 **1.12** | 1.16 |
| sieve, 50M | 48.9 | 48.9 | 48.9 | 49.1 | 48.8 | 48.9 | 48.8 | 48.8 |
| matrix multiply, 800x800 | 15.9 | 15.9 | 15.9 | 16.1 | 15.9 | 15.9 | 15.9 | 15.9 |
| n-body, 5M steps | 1.23 | 1.23 | 1.25 | 🔴 1.39 | 🟢 **1.16** | 🟢 **1.17** | 🟢 **1.14** | 🟢 **1.17** |
| collatz, 5M | 🟢 **1.19** | 🟢 **1.19** | 🟢 **1.19** | 🔴 1.39 | 🟢 **1.16** | 🟢 **1.17** | 🟢 **1.16** | 🟢 **1.16** |
| words | 110 | 110 | 110 | 🔴 179 | 🟢 **25** | 🔴 175 | – | – |
| trees | 9.23 | 9.23 | 9.23 | 🟢 **8.95** | 11.4 | 🔴 13.2 | – | – |
| sort | 83.2 | 82.5 | 🔴 98.4 | 71.1 | 🟢 **24.1** | 94.3 | – | – |
| text | 105 | 105 | 🔴 157 | 81.1 | 🟢 **39** | 110 | – | – |
| pipeline | 21.1 | 🟢 **20.3** | 🔴 57.8 | 🟢 **20.5** | 🟢 **20.2** | 🟢 **20.3** | – | – |

Size of the built program in KB, same builds:

<!-- chart: size-m3 unit=" KB" title="Size of the built program, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5" -->
![Size of the built program, Apple M3 Ultra](bench/charts/size-m3.svg)

| | Fledge release | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt |
|---|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 181 | 164 | 🔴 460 | 🟢 **32.7** | 35.2 | 🟢 **32.7** | 🟢 **32.7** |
| sieve, 50M | 164 | 164 | 🔴 460 | 🟢 **32.7** | 35.4 | 🟢 **32.8** | 🟢 **32.9** |
| matrix multiply, 800x800 | 180 | 164 | 🔴 460 | 🟢 **32.7** | 35.3 | 🟢 **32.9** | 🟢 **32.9** |
| n-body, 5M steps | 180 | 164 | 🔴 460 | 🟢 **32.6** | 35.2 | 49 | 49 |
| collatz, 5M | 164 | 164 | 🔴 460 | 🟢 **32.7** | 35.2 | 🟢 **32.8** | 🟢 **32.7** |
| words | 181 | 164 | 🔴 479 | 🟢 **33** | 39 | – | – |
| trees | 184 | 164 | 🔴 460 | 🟢 **32.8** | 35.4 | – | – |
| sort | 197 | 164 | 🔴 480 | 🟢 **32.9** | 37.5 | – | – |
| text | 181 | 164 | 🔴 477 | 🟢 **32.9** | 37.7 | – | – |
| pipeline | 180 | 164 | 🔴 460 | 🟢 **32.7** | 35.4 | – | – |

n-body was 0.166 s in release builds before two changes: struct literals of one array literal now share one block, and a loop keeps the fields it changes of one struct in C locals, after checking that no other variable holds the same struct (see src/cache.rs).
Fledge fast (`fledge build` without `--release`) has no unrolling or vector instructions, so matmul and fib stay behind there.

ASM x86 and ASM ARM are plain hand-written assembly: one step of the source at a time, values kept in memory, no unrolling or vector instructions.
So they lose to compilers, which turn the second call of fib into a loop, use NEON or SSE for matmul, keep the bodies of n-body in registers and schedule the loops.
ASM ARM opt (`bench/*/*.arm64.opt.s`) does these things by hand and more (a 4x8 register block in matmul, all trailing halvings at once in collatz, counting the last primes 16 bytes at a time), and is then the fastest.

Size of the source code in tokens, without comments, Fledge indented with tabs by `fledge fmt` (`node bench/tokens.cjs`, tokenizer o200k_base):

<!-- chart: tokens title="Size of the source in tokens" caption="tokenizer o200k_base" -->
![Size of the source in tokens](bench/charts/tokens.svg)

| | Fledge | Rust | C | C++ | ASM x86 | C# | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| collatz | 🟢 **123** | 144 | 152 | 148 | 🔴 279 | 🟢 **120** | 137 | 128 | 141 | 134 | 220 |
| fib | 47 | 55 | 66 | 67 | 🔴 225 | 🟢 **37** | 60 | 45 | 68 | 44 | 129 |
| matmul | 179 | 207 | 243 | 217 | 🔴 869 | 158 | 191 | 🟢 **140** | 191 | 148 | 337 |
| nbody | 910 | 904 | 899 | 897 | 🔴 1573 | 855 | 909 | 815 | 🟢 **779** | 870 | 988 |
| pipeline | 🟢 **89** | 127 | 187 | 160 | – | 100 | 140 | 103 | 129 | 110 | 🔴 230 |
| sieve | 95 | 128 | 139 | 134 | 🔴 254 | 🟢 **88** | 117 | 99 | 113 | 123 | 226 |
| sort | 190 | 222 | 🔴 441 | 283 | – | 🟢 **180** | 235 | 🟢 **176** | 241 | 203 | 405 |
| text | 🟢 **196** | 238 | 🔴 542 | 489 | – | 208 | 262 | 210 | 238 | 222 | 471 |
| trees | 207 | 221 | 317 | 267 | – | 🟢 **174** | 210 | 🟢 **170** | 207 | 244 | 🔴 437 |
| words | 254 | 303 | 🔴 889 | 410 | – | 🟢 **244** | 326 | 🟢 **246** | 333 | 263 | 564 |
| **total** | 2290 | 2549 | 3875 | 3072 | – | 🟢 **2164** | 2587 | 🟢 **2132** | 2440 | 2361 | 🔴 4007 |

### Against C#, Java, Kotlin, Go, Swift and Zig

The same ten programs, written as usual in six more compiled languages with their standard libraries
(bench/NAME/NAME.cs, .java, .kt, .go, .swift, .zig; built by [bench/langs.py](bench/langs.py)); all print the same.
They are measured in the same runs as the table above, interleaved with it, so Fledge, Rust and C are repeated here.

- C#: .NET 10, `dotnet publish -c Release`; "C#" runs on the JIT (tiered, with dynamic PGO), "C# AOT" is NativeAOT.
- Java: OpenJDK 25 (LTS), `javac` and `java -cp`, default flags (G1). Kotlin 2.5 runs on the same JVM.
  GraalVM native-image is left out: it needs about 1 GB of disk that this machine did not have.
- Go 1.27 (`go build`), Swift 6.2 (`swiftc -O`), Zig 0.17 (`-O ReleaseSafe`).
- Times are whole processes, as for every other column: JVM and .NET start-up, class loading and JIT warm-up
  count. That is what an agent waits for when it runs a program once. In one JVM after warm-up, fib(42) takes
  STEADY_FIB s and matmul STEADY_MM s (bench/run.py measures 0.688 s and 0.188 s from the command line).
- Safety: Fledge, Swift and Zig ReleaseSafe check array bounds and integer overflow; Rust, C#, Java, Kotlin and
  Go check bounds but let integers wrap; C checks neither. "Zig fast" is ReleaseFast, which drops both checks.
- Sizes: C# is its .dll (it needs the .NET runtime, about 70 MB), Java its .jar and Kotlin its .jar with the
  Kotlin library (both need a JVM, about 300 MB); the others are the whole program.
- Swift runs its code inside `func main()`: variables at the top of main.swift are globals, checked on every access
  (matmul took 0.99 s that way). Go sorts with `slices.SortStableFunc`; `sort.SliceStable` took 2.6 s on sort.

Run time in seconds:

<!-- chart: langs-run-time-m3 unit=" s" title="Run time against C#, Java, Kotlin, Go, Swift, Zig" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5" -->
![Run time against C#, Java, Kotlin, Go, Swift, Zig](bench/charts/langs-run-time-m3.svg)

| | Fledge release | Rust | C | C# | C# AOT | Java | Kotlin | Go | Swift | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.393** | 0.744 | 0.702 | 0.753 | 🔴 1.14 | 0.688 | 0.71 | 0.816 | 0.93 | 0.936 | 0.744 |
| sieve, 50M | 0.157 | 0.172 | 0.164 | 🔴 0.201 | 0.174 | 🔴 0.207 | 0.198 | 🟢 **0.152** | 0.184 | 🟢 **0.153** | 🟢 **0.156** |
| matrix multiply, 800x800 | 🟢 **0.0792** | 🟢 **0.0793** | 🟢 **0.0775** | 🔴 0.357 | 0.191 | 0.188 | 0.202 | 0.158 | 0.0803 | 0.157 | 0.157 |
| n-body, 5M steps | 🟢 **0.123** | 0.132 | 🟢 **0.126** | 🔴 0.4 | 0.213 | 0.262 | 0.269 | 0.191 | 0.203 | 0.127 | 0.127 |
| collatz, 5M | 🟢 **0.659** | 🟢 **0.662** | 🟢 **0.653** | 0.88 | 🔴 1.06 | 0.955 | 0.855 | 0.897 | 1.02 | 🔴 1.05 | 🟢 **0.663** |
| words | 0.17 | 0.272 | 🟢 **0.0882** | 🔴 0.731 | 0.709 | 0.425 | 0.442 | 0.283 | 0.69 | 0.193 | 0.158 |
| trees | 🟢 **0.0293** | 0.186 | 0.348 | 0.151 | 0.0836 | 0.0861 | 0.0971 | 0.0997 | 🔴 0.589 | 0.0524 | 0.047 |
| sort | 🟢 **0.0582** | 0.294 | 0.368 | 🔴 0.942 | 0.894 | 🔴 0.93 | 🔴 0.923 | 🔴 0.938 | 0.212 | 0.543 | 0.595 |
| text | 0.105 | 0.174 | 0.142 | 0.391 | 0.345 | 0.444 | 0.409 | 0.277 | 🔴 1.14 | 0.132 | 🟢 **0.0899** |
| pipeline | 🟢 **0.0135** | 0.0492 | 0.0474 | 0.208 | 🔴 0.868 | 0.117 | 0.545 | 0.0795 | 0.0974 | 0.0797 | 0.0745 |

Peak memory in MB:

<!-- chart: langs-memory-m3 unit=" MB" title="Peak memory against C#, Java, Kotlin, Go, Swift, Zig" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5" -->
![Peak memory against C#, Java, Kotlin, Go, Swift, Zig](bench/charts/langs-memory-m3.svg)

| | Fledge release | Rust | C | C# | C# AOT | Java | Kotlin | Go | Swift | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **1.19** | 1.38 | 🟢 **1.16** | 36.1 | 6.38 | 39.6 | 🔴 41.5 | 3.95 | 1.52 | 1.5 | 1.31 |
| sieve, 50M | 🟢 **48.9** | 🟢 **49.1** | 🟢 **48.8** | 82.6 | 53.6 | 🔴 88 | 🔴 89.2 | 52.7 | 🟢 **49.2** | 🟢 **49.2** | 🟢 **49** |
| matrix multiply, 800x800 | 🟢 **15.9** | 🟢 **16.1** | 🟢 **15.9** | 52.2 | 21 | 57.2 | 🔴 61.8 | 19.7 | 🟢 **16.2** | 🟢 **16.2** | 🟢 **16** |
| n-body, 5M steps | 1.23 | 1.39 | 🟢 **1.16** | 35.9 | 6.52 | 41.1 | 🔴 43.2 | 3.92 | 1.52 | 1.5 | 1.36 |
| collatz, 5M | 🟢 **1.19** | 1.39 | 🟢 **1.16** | 36.3 | 6.05 | 40.3 | 🔴 41.7 | 3.91 | 1.52 | 1.52 | 1.33 |
| words | 110 | 179 | 🟢 **25** | 225 | 191 | 🔴 557 | 🔴 557 | 195 | 305 | 110 | 91.7 |
| trees | 9.23 | 8.95 | 11.4 | 56.3 | 22.9 | 🔴 178 | 🔴 180 | 16.5 | 19.3 | 3.52 | 🟢 **3.39** |
| sort | 83.2 | 71.1 | 🟢 **24.1** | 176 | 131 | 190 | 🔴 196 | 75.6 | 56.5 | 53 | 44.9 |
| text | 105 | 81.1 | 🟢 **39** | 282 | 247 | 555 | 🔴 592 | 125 | 130 | 61.2 | 58.9 |
| pipeline | 21.1 | 🟢 **20.5** | 🟢 **20.2** | 55.9 | 44.5 | 62.2 | 🔴 775 | 23.9 | 🟢 **20.6** | 🟢 **20.6** | 🟢 **20.4** |

Size of the built program in KB (C#, Java and Kotlin without their runtime):

<!-- chart: langs-size-m3 unit=" KB" title="Program size against C#, Java, Kotlin, Go, Swift, Zig" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5" -->
![Program size against C#, Java, Kotlin, Go, Swift, Zig](bench/charts/langs-size-m3.svg)

| | Fledge release | Rust | C | C# | C# AOT | Java | Kotlin | Go | Swift | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 181 | 460 | 32.7 | 4.5 | 1.21e+03 | 🟢 **0.793** | 🔴 5.74e+03 | 2.36e+03 | 49.5 | 516 | 388 |
| sieve, 50M | 164 | 460 | 32.7 | 4.5 | 1.21e+03 | 🟢 **0.838** | 🔴 5.74e+03 | 2.36e+03 | 49.8 | 516 | 388 |
| matrix multiply, 800x800 | 180 | 460 | 32.7 | 5 | 1.22e+03 | 🟢 **0.973** | 🔴 5.74e+03 | 2.36e+03 | 50.5 | 517 | 388 |
| n-body, 5M steps | 180 | 460 | 32.6 | 6 | 1.22e+03 | 🟢 **2.28** | 🔴 5.74e+03 | 2.36e+03 | 52.4 | 516 | 388 |
| collatz, 5M | 164 | 460 | 32.7 | 4.5 | 1.21e+03 | 🟢 **0.853** | 🔴 5.74e+03 | 2.36e+03 | 49.5 | 516 | 388 |
| words | 181 | 479 | 33 | 6.5 | 1.58e+03 | 🟢 **2.01** | 🔴 5.75e+03 | 2.38e+03 | 57.9 | 535 | 405 |
| trees | 184 | 460 | 32.8 | 7 | 1.21e+03 | 🟢 **1.96** | 🔴 5.74e+03 | 2.37e+03 | 51.5 | 517 | 388 |
| sort | 197 | 480 | 32.9 | 8 | 1.26e+03 | 🟢 **2.41** | 🔴 5.75e+03 | 2.37e+03 | 54.1 | 551 | 421 |
| text | 181 | 477 | 32.9 | 5.5 | 1.22e+03 | 🟢 **1.54** | 🔴 5.74e+03 | 2.41e+03 | 56.1 | 518 | 389 |
| pipeline | 180 | 460 | 32.7 | 5.5 | 1.24e+03 | 🟢 **1.39** | 🔴 5.74e+03 | 2.36e+03 | 50.3 | 516 | 388 |

Fledge release is the fastest of these languages, or within noise of the fastest (Go is 3% ahead on sieve), on every
program but two: Zig with ReleaseFast (no checks) is faster on words (0.158 s against 0.17) and text (0.090 against
0.105); Zig with the same checks as Fledge is not. JVM and .NET programs pay 40 to 100 ms of start-up and warm-up in each run and
use 35 to 600 MB; a Go program starts at 4 MB. Zig needs less memory than Fledge on trees, sort and text
(it frees each tree at once and keeps names in one buffer), Swift on sort. Swift builds the smallest programs
(50 KB against Fledge's 164 to 197 KB). In tokens, Kotlin (2,132) and C# (2,164) write these programs shorter than
Fledge (2,290); Swift, Go, Java, Rust and Zig need more. The build time of minidb: Fledge checks and builds faster
than all of them; Go's optimised build (527 ms) is close, and Rust and Go are faster after a change in one file.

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
| blur | 🟢 **0.338** | 🔴 0.663 | 🟢 **0.338** | 🔴 0.654 | 🟢 **0.338** | 🟢 **0.339** |
| mandel | 🟢 **0.343** | 🔴 0.484 | 🟢 **0.343** | 🔴 0.482 | 🟢 **0.339** | 🟢 **0.343** |
| pbr | 0.0558 | 0.0562 | 0.056 | 0.0561 | 0.056 | 0.0561 |
| reduce | 🔴 0.153 | 🔴 0.155 | 🟢 **0.147** | 🟢 **0.149** | 🟢 **0.145** | 🔴 0.153 |
| particles | 0.379 | 0.378 | 0.378 | 0.38 | 0.382 | 0.379 |

### compile time, ms

![shaders: compile time, ms](bench/charts/shaders-compile-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|---:|
| blur | 7.5 | 8.9 | 🔴 114.4 | 🟢 **4.7** | 72.7 | 24.3 |
| mandel | 6.5 | 7.4 | 39.1 | 🟢 **4.6** | 🔴 68.6 | 21.1 |
| pbr | 8.2 | 6.7 | 34.5 | 🟢 **5.0** | 🔴 139.3 | 43.6 |
| reduce | 8.8 | 8.8 | 49.6 | 🟢 **6.3** | 🔴 76.3 | 24.8 |
| particles | 🟢 **8.5** | 🟢 **8.6** | 40.4 | 8.9 | 🔴 92.2 | 24.3 |

### source, tokens (o200k_base)

![shaders: source, tokens (o200k_base)](bench/charts/shaders-tokens.svg)

| | fledge | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|
| blur | 🟢 **211** | 257 | 🔴 283 | 260 | 259 |
| mandel | 🟢 **210** | 237 | 🔴 277 | 244 | 219 |
| pbr | 🟢 **690** | 🔴 758 | 🔴 771 | 692 | 🟢 **671** |
| reduce | 🟢 **105** | 134 | 🔴 172 | 145 | 126 |
| particles | 🟢 **167** | 204 | 🔴 227 | 191 | 180 |

Compile time is one call of each compiler; for MSL that is `xcrun metal -c`, which also optimizes to AIR, so it is not the same work. Fledge has the fewest tokens in every shader; in `pbr` it ties HLSL, whose `cbuffer` fields are global names. Slang and rust-gpu are not measured yet.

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
Fledge interp is the bytecode interpreter. Run time in seconds:

<!-- chart: scripting-run-time unit=" s" title="Run time from source" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 8-11, median of 5" -->
![Run time from source](bench/charts/scripting-run-time.svg)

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
![Start-up: hello world](bench/charts/scripting-startup.svg)

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby YJIT | Lua 5.5 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello world | 3.67 | 3.42 | 🔴 50.9 | 7.24 | 12.5 | 48.2 | 48.4 | 14.8 | 30.9 | 34.3 | 2.46 | 🟢 **2.31** |

Peak memory in MB:

<!-- chart: scripting-memory unit=" MB" title="Peak memory, run from source" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 8-11, median of 5" -->
![Peak memory, run from source](bench/charts/scripting-memory.svg)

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

## Status

Version 0.5, experimental. Memory is freed by regions the compiler finds (loop rounds, also those that keep values in older data, and functions), without a collector or pauses; see spec/memory.md.
