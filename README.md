<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/fledge-logo-white.svg">
    <img alt="Fledge" src="assets/logo/fledge-logo.svg" width="360">
  </picture>
</p>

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
	assert total([Item { name: "tea", price: 1.5 }])==1.5
}
```

- **The whole language fits in one prompt.** `fledge spec` prints [SPEC.md](SPEC.md).
- **Errors are JSON with ready fixes.** `fledge fix` applies them, including habits from other languages such as `let mut`, `;`, `i32` or a missing `return`.
- **Sized numbers.** `int` has 32 bits and stops on overflow instead of giving a wrong result; `long`, `u64`, `i128` and `u128` are there for more, and arrays and structs can store `u8` to `f32`.
- **Two backends.** Cranelift for instant runs and tests, C through clang or gcc for optimised builds.
- **Programs of several files.** `fledge outline` prints the headers of a file, so an agent can use it without reading all of it.
- **Standard modules and C.** `use NAME` gives a module built into the compiler, `fledge spec NAME` its page. `extern fn` calls C libraries directly (`fledge spec c`); see std/README.md for adding a module. Windows COM APIs (Direct3D 12, DXGI) through bindings that `fledge bind` writes from Microsoft's metadata (spec/bind.md, examples/d3d12; experimental).
- **Tests are part of the language.** A failed `assert` reports both values.
- **A skill for agents.** skills/fledge/SKILL.md follows the Agent Skills format: copy the folder into your agent's skills to give it the loop of check, fix and test, and the rules for Fledge code.

## Install

macOS (arm64, x64) and Linux (x64, arm64):

```
curl -fsSL https://raw.githubusercontent.com/chromealex/fledge/main/install.sh | sh
```

Windows x64 (PowerShell):

```
irm https://raw.githubusercontent.com/chromealex/fledge/main/install.ps1 | iex
```

Homebrew: packaging/homebrew/fledge.rb (a formula for a tap). Or download an archive from
[GitHub releases](https://github.com/chromealex/fledge/releases) and put `fledge` on your PATH: it is one file that
carries the runtime and the standard modules.

The installers put `fledge` in `~/.fledge/bin` (`%USERPROFILE%\.fledge\bin`), check the SHA-256 of the download and
say how to add it to PATH. `sh -s -- --prefix DIR --version 1.0.0` (or `FLEDGE_INSTALL`, `FLEDGE_VERSION`) picks
another folder or release. Check with `fledge --version`. `fledge build` needs a C compiler: clang or gcc
(`xcode-select --install` on macOS, `apt install clang` on Debian and Ubuntu), MinGW-w64 gcc on Windows (MSYS2 or
winlibs). `check`, `fix`, `test` and `run` need nothing else. Changes: CHANGELOG.md.

## Use

Building Fledge from source needs Rust and a C compiler. Running programs (`check`, `fix`, `test`, `run`) needs nothing else;
`build` uses the C compiler of the system to link and, with `--release`, to optimise. Tested on Linux x86-64 and arm64, macOS arm64
and Windows x64 (CI: .github/workflows/ci.yml).

macOS: the `fledge` binaries need macOS 11.0 or later, on Apple silicon and Intel. Tested on macOS 15; macOS 11 to 14 are
supported by design but untested. Which macOS the programs you build need: `fledge spec tools`.

Windows: Fledge uses MinGW-w64 gcc (MSYS2, winlibs, or the one on GitHub runners) for C, and Rust's GNU toolchain:
`rustup default stable-x86_64-pc-windows-gnu`, with gcc (binutils 2.38 or newer, 2022) on PATH. Builds write NAME.exe. The tests run in Git Bash.
Differences: `/dev/null` means NUL; arguments and paths are UTF-8 (Windows cannot pass bytes that are not).

```
cargo build --release
target/release/fledge test tests/ok/language.fdg
target/release/fledge build --release bench/nbody/nbody.fdg -o nbody
```

`--release --native` builds for the processor of this machine only. `--release --emit-c out.c` also keeps the generated C. Long sorts, and in release builds long loops in `map`, `filter`, `sum` and the like, use all cores; the environment variable `FLEDGE_THREADS` sets the number of threads, and 1 turns this off. A few hot loops of the runtime and the standard modules (find, split and replace on texts, regex prefilters, base64 and hex) have hand-written vector code for ARM64 (NEON) and x86-64 (SSE2, AVX2 when the processor has it), chosen when the program starts; `FLEDGE_NO_ASM=1` runs the plain C instead.
`build --release` compiles its C in parts on all cores and keeps the object files in `~/Library/Caches/fledge` (macOS) or `$XDG_CACHE_HOME/fledge`, so building again after a small change is quick; `FLEDGE_CACHE` sets another folder, `FLEDGE_CACHE=off` keeps nothing.

### Editors

`fledge lsp` is a language server (diagnostics, fixes as code actions, formatting, hover with types, go to definition,
symbols, completion). editors/vscode is the VS Code extension, editors/textmate/fledge.tmLanguage.json a grammar for
other editors. Setup for VS Code, Neovim, Helix and others: spec/editors.md.

## Benchmarks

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
byte for byte. Fledge runs faster and builds 4 to 14 times faster, with a binary 3.8x smaller and 8% fewer tokens of source,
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

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt | Zero |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.393** | 🟢 **0.39** | 0.992 | 0.744 | 0.702 | 0.703 | 0.946 | 0.558 | 🔴 1.64 |
| sieve, 50M | 0.157 | 0.157 | 🔴 0.188 | 0.172 | 0.164 | 0.168 | 0.169 | 🟢 **0.118** | – |
| matrix multiply, 800x800 | 0.0792 | 0.078 | 🔴 0.298 | 0.0793 | 0.0775 | 0.0796 | 0.157 | 🟢 **0.0333** | – |
| n-body, 5M steps | 0.123 | 0.124 | 🔴 0.21 | 0.132 | 0.126 | 0.127 | 🔴 0.206 | 🟢 **0.119** | – |
| collatz, 5M | 0.659 | 0.65 | 0.9 | 0.662 | 0.653 | 0.659 | 0.89 | 🟢 **0.425** | 🔴 3.68 |
| words | 0.17 | 0.172 | 0.228 | 🔴 0.272 | 🟢 **0.0882** | 0.204 | – | – | – |
| trees | 🟢 **0.0293** | 🟢 **0.0286** | 0.0703 | 0.186 | 🔴 0.348 | 0.335 | – | – | – |
| sort | 🟢 **0.0582** | 0.0876 | 0.0822 | 0.294 | 🔴 0.368 | 0.237 | – | – | – |
| text | 🟢 **0.105** | 🟢 **0.105** | 0.166 | 0.174 | 0.142 | 🔴 0.264 | – | – | – |
| pipeline | 🟢 **0.0135** | 0.0597 | 🔴 0.121 | 0.0492 | 0.0474 | 0.0705 | – | – | – |

Peak memory in MB, same runs. Before loops that store into older data got their own arena for each round
(spec/memory.md), Fledge release needed 179 MB for words and 202 MB for text; now each round's words and cells are freed.

<!-- chart: memory-m3 unit=" MB" title="Peak memory, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5" -->
![Peak memory, Apple M3 Ultra](bench/charts/memory-m3.svg)

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt | Zero |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 1.19 | 1.19 | 1.19 | 🔴 1.38 | 1.16 | 1.17 | 🟢 **1.12** | 1.16 | 🟢 **1.14** |
| sieve, 50M | 48.9 | 48.9 | 48.9 | 49.1 | 48.8 | 48.9 | 48.8 | 48.8 | – |
| matrix multiply, 800x800 | 15.9 | 15.9 | 15.9 | 16.1 | 15.9 | 15.9 | 15.9 | 15.9 | – |
| n-body, 5M steps | 1.23 | 1.23 | 1.25 | 🔴 1.39 | 🟢 **1.16** | 🟢 **1.17** | 🟢 **1.14** | 🟢 **1.17** | – |
| collatz, 5M | 1.19 | 1.19 | 1.19 | 🔴 1.39 | 🟢 **1.16** | 🟢 **1.17** | 🟢 **1.16** | 🟢 **1.16** | 🟢 **1.14** |
| words | 110 | 110 | 110 | 🔴 179 | 🟢 **25** | 🔴 175 | – | – | – |
| trees | 9.23 | 9.23 | 9.23 | 🟢 **8.95** | 11.4 | 🔴 13.2 | – | – | – |
| sort | 83.2 | 82.5 | 🔴 98.4 | 71.1 | 🟢 **24.1** | 94.3 | – | – | – |
| text | 105 | 105 | 🔴 157 | 81.1 | 🟢 **39** | 110 | – | – | – |
| pipeline | 21.1 | 🟢 **20.3** | 🔴 57.8 | 🟢 **20.5** | 🟢 **20.2** | 🟢 **20.3** | – | – | – |

Size of the built program in KB, same builds:

<!-- chart: size-m3 unit=" KB" title="Size of the built program, Apple M3 Ultra" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5" -->
![Size of the built program, Apple M3 Ultra](bench/charts/size-m3.svg)

| | Fledge release | Fledge fast | Rust | C | C++ | ASM ARM | ASM ARM opt | Zero |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 52 | 51 | 🔴 460 | 🟢 **32.7** | 35.2 | 🟢 **32.7** | 🟢 **32.7** | 52.6 |
| sieve, 50M | 52 | 52 | 🔴 460 | 🟢 **32.7** | 35.4 | 🟢 **32.8** | 🟢 **32.9** | – |
| matrix multiply, 800x800 | 52 | 52 | 🔴 460 | 🟢 **32.7** | 35.3 | 🟢 **32.9** | 🟢 **32.9** | – |
| n-body, 5M steps | 52 | 52 | 🔴 460 | 🟢 **32.6** | 35.2 | 49 | 49 | – |
| collatz, 5M | 51 | 51 | 🔴 460 | 🟢 **32.7** | 35.2 | 🟢 **32.8** | 🟢 **32.7** | 52.5 |
| words | 69 | 71 | 🔴 479 | 🟢 **33** | 39 | – | – | – |
| trees | 72 | 53 | 🔴 460 | 🟢 **32.8** | 35.4 | – | – | – |
| sort | 70 | 70 | 🔴 480 | 🟢 **32.9** | 37.5 | – | – | – |
| text | 69 | 70 | 🔴 477 | 🟢 **32.9** | 37.7 | – | – | – |
| pipeline | 53 | 52 | 🔴 460 | 🟢 **32.7** | 35.4 | – | – | – |

n-body was 0.166 s in release builds before two changes: struct literals of one array literal now share one block, and a loop keeps the fields it changes of one struct in C locals, after checking that no other variable holds the same struct (see src/cache.rs).
Fledge fast (`fledge build` without `--release`) has no unrolling or vector instructions, so matmul and fib stay behind there.

ASM x86 and ASM ARM are plain hand-written assembly: one step of the source at a time, values kept in memory, no unrolling or vector instructions.
So they lose to compilers, which turn the second call of fib into a loop, use NEON or SSE for matmul, keep the bodies of n-body in registers and schedule the loops.
ASM ARM opt (`bench/*/*.arm64.opt.s`) does these things by hand and more (a 4x8 register block in matmul, all trailing halvings at once in collatz, counting the last primes 16 bytes at a time), and is then the fastest.

Size of the source code in tokens, without comments, Fledge as `fledge fmt` writes it (tabs, no blanks around binary operators) (`node bench/tokens.cjs`, tokenizer o200k_base):

<!-- chart: tokens title="Size of the source in tokens" caption="tokenizer o200k_base" -->
![Size of the source in tokens](bench/charts/tokens.svg)

| | Fledge | Rust | C | C++ | ASM x86 | C# | Java | Kotlin | Go | Swift | Zig | Zero |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| collatz | 🟢 **117** | 144 | 152 | 148 | 🔴 279 | 🟢 **120** | 137 | 128 | 141 | 134 | 220 | 224 |
| fib | 43 | 55 | 66 | 67 | 🔴 225 | 🟢 **37** | 60 | 45 | 68 | 44 | 129 | 113 |
| matmul | 165 | 207 | 243 | 217 | 🔴 869 | 158 | 191 | 🟢 **140** | 191 | 148 | 337 | – |
| nbody | 888 | 904 | 899 | 897 | 🔴 1573 | 855 | 909 | 815 | 🟢 **779** | 870 | 988 | – |
| pipeline | 🟢 **83** | 127 | 187 | 160 | – | 100 | 140 | 103 | 129 | 110 | 🔴 230 | – |
| sieve | 92 | 128 | 139 | 134 | 🔴 254 | 🟢 **88** | 117 | 99 | 113 | 123 | 226 | – |
| sort | 🟢 **178** | 222 | 🔴 441 | 283 | – | 🟢 **180** | 235 | 🟢 **176** | 241 | 203 | 405 | – |
| text | 🟢 **182** | 238 | 🔴 542 | 489 | – | 208 | 262 | 210 | 238 | 222 | 471 | – |
| trees | 193 | 221 | 317 | 267 | – | 🟢 **174** | 210 | 🟢 **170** | 207 | 244 | 🔴 437 | – |
| words | 🟢 **233** | 303 | 🔴 889 | 410 | – | 244 | 326 | 246 | 333 | 263 | 564 | – |
| **total** | 🟢 **2174** | 2549 | 3875 | 3072 | – | 🟢 **2164** | 2587 | 🟢 **2132** | 2440 | 2361 | 🔴 4007 | – |

### Against C#, Java, Kotlin, Go, Swift and Zig

The same ten programs, written as usual in six more compiled languages with their standard libraries
(bench/NAME/NAME.cs, .java, .kt, .go, .swift, .zig; built by [bench/langs.py](bench/langs.py)); all print the same.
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

Size of the built program in KB (C#, Java and Kotlin without their runtime; Fledge, Rust and C as in the size table
above, built later than the rest, with dead code stripped from Fledge programs):

<!-- chart: langs-size-m3 unit=" KB" title="Program size against C#, Java, Kotlin, Go, Swift, Zig" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 14-31, best of 5" -->
![Program size against C#, Java, Kotlin, Go, Swift, Zig](bench/charts/langs-size-m3.svg)

| | Fledge release | Rust | C | C# | C# AOT | Java | Kotlin | Go | Swift | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(42) | 52 | 460 | 32.7 | 4.5 | 1.21e+03 | 🟢 **0.793** | 🔴 5.74e+03 | 2.36e+03 | 49.5 | 516 | 388 |
| sieve, 50M | 52 | 460 | 32.7 | 4.5 | 1.21e+03 | 🟢 **0.838** | 🔴 5.74e+03 | 2.36e+03 | 49.8 | 516 | 388 |
| matrix multiply, 800x800 | 52 | 460 | 32.7 | 5 | 1.22e+03 | 🟢 **0.973** | 🔴 5.74e+03 | 2.36e+03 | 50.5 | 517 | 388 |
| n-body, 5M steps | 52 | 460 | 32.6 | 6 | 1.22e+03 | 🟢 **2.28** | 🔴 5.74e+03 | 2.36e+03 | 52.4 | 516 | 388 |
| collatz, 5M | 51 | 460 | 32.7 | 4.5 | 1.21e+03 | 🟢 **0.853** | 🔴 5.74e+03 | 2.36e+03 | 49.5 | 516 | 388 |
| words | 69 | 479 | 33 | 6.5 | 1.58e+03 | 🟢 **2.01** | 🔴 5.75e+03 | 2.38e+03 | 57.9 | 535 | 405 |
| trees | 72 | 460 | 32.8 | 7 | 1.21e+03 | 🟢 **1.96** | 🔴 5.74e+03 | 2.37e+03 | 51.5 | 517 | 388 |
| sort | 70 | 480 | 32.9 | 8 | 1.26e+03 | 🟢 **2.41** | 🔴 5.75e+03 | 2.37e+03 | 54.1 | 551 | 421 |
| text | 69 | 477 | 32.9 | 5.5 | 1.22e+03 | 🟢 **1.54** | 🔴 5.74e+03 | 2.41e+03 | 56.1 | 518 | 389 |
| pipeline | 53 | 460 | 32.7 | 5.5 | 1.24e+03 | 🟢 **1.39** | 🔴 5.74e+03 | 2.36e+03 | 50.3 | 516 | 388 |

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
Files: [bench/zero/](bench/zero/).

**What Zero 0.3.4 can express.** Its compiled subset has no heap (`PageAlloc`/`GeneralAlloc` "do not lower to direct
backends yet", BLD004), at most 128 KiB of fixed arrays per function (MEM003), no `f32`/`f64` locals (BLD004, also
in its experimental LLVM backend), no `sqrt`, no bit operators or shifts (`&`, `>>`: parse error), no `+=`, no text
constants, no `World` passed to a helper function, no growable arrays, maps or comparator sort (`std.sort` is
insertion sort of ints), and formats only `i32`, `u32`, `usize`. Of the ten programs only **fib** and **collatz** port
one to one ([fib.0](bench/fib/fib.0), [collatz.0](bench/collatz/collatz.0)); sieve (50 MB of flags), matmul and
n-body (floats), words, trees, sort, text and pipeline (heap, maps, records) do not. minidb and logscope do not
either (heap, floats, files, regex, SQLite, threads).

`python3 bench/zero/bench.py 5`: best of 5, all versions interleaved, M3 Ultra, macOS 15.6, 18 December 2026,
load 24-34 (other jobs running). Run time in seconds:

<!-- chart: zero-run unit=" s" title="Fledge vs Zero 0.3.4: run time" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 24-34, best of 5" -->
![Fledge vs Zero 0.3.4: run time](bench/charts/zero-run.svg)

| | Fledge release | Fledge fast | Rust | C | Zero |
|---|---:|---:|---:|---:|---:|
| fib(42) | 🟢 **0.39** | 0.997 | 0.745 | 0.699 | 🔴 1.64 |
| collatz, 5M | 🟢 **0.652** | 0.887 | 🟢 **0.651** | 🟢 **0.65** | 🔴 3.68 |

Build time in ms (Zero: `zero import` of the source into its graph store plus `zero build`, cache emptied; a
rebuild from its cache takes ~20 ms):

<!-- chart: zero-build unit=" ms" title="Fledge vs Zero 0.3.4: build time" caption="M3 Ultra, macOS 15.6, 18 December 2026, load 24-34, best of 5" -->
![Fledge vs Zero 0.3.4: build time](bench/charts/zero-build.svg)

| | Fledge release | Fledge fast | Rust | C | Zero |
|---|---:|---:|---:|---:|---:|
| fib(42) | 59 | 🟢 **44** | 97 | 56 | 🔴 327 |
| collatz, 5M | 56 | 🟢 **43** | 94 | 53 | 🔴 318 |

Size of the program in KB (peak memory is 1.1-1.4 MB for all, Zero lowest at 1.14):

<!-- chart: zero-size unit=" KB" title="Fledge vs Zero 0.3.4: program size" caption="M3 Ultra, macOS 15.6, 18 December 2026" -->
![Fledge vs Zero 0.3.4: program size](bench/charts/zero-size.svg)

| | Fledge release | Fledge fast | Rust | C | Zero |
|---|---:|---:|---:|---:|---:|
| fib(42) | 181 | 164 | 🔴 460 | 🟢 **32.7** | 52.6 |
| collatz, 5M | 164 | 164 | 🔴 460 | 🟢 **32.6** | 52.5 |

Source tokens (o200k_base, `node bench/tokens.cjs`): fib 47 Fledge / 113 Zero, collatz 123 / 224. Zero needs
explicit types on every local, `world.out.write` of a formatted `Maybe<Span<u8>>` instead of `print`, and `while`
with a counter.

**Errors and fixes, no LLM** (`python3 bench/zero/repair/repair.py`, [repair.json](bench/zero/repair/repair.json)).
logscope's mistake set cannot go into Zero, so its kinds ([mutations.py](bench/zero/repair/mutations.py): wrong
types, misspelt names, habits like `x++`, `or`, `===`, `null`, `let mut`, `;`, `.append`, `.unwrap()`, unhandled
errors, off-by-one, wrong comparison, assignment to a parameter, shadowing) were put into logstat, a small log summary
written in both ([logstat.fdg](bench/zero/repair/logstat.fdg), [logstat.0](bench/zero/repair/logstat.0)), 25 mistakes
in both plus 4 Zero-only ones. Zero's readable `zero check` text is what its docs tell agents to read; its
`--json` adds ~400 tokens of fixed facts to every answer.

<!-- chart: zero-repair unit="" title="Fledge vs Zero: 25 mistakes in both" caption="no LLM; one run of the fix tool" higher -->
![Fledge vs Zero: 25 mistakes in both](bench/charts/zero-repair.svg)

<!-- higher is better -->
| | Fledge | Zero |
|---|---:|---:|
| found by the compiler | 🔴 21 | 🟢 **22** |
| first message points to the right line | 🟢 **22** | 🔴 21 |
| fixed by one run of the fix tool | 🟢 **9** | 🔴 0 |

<!-- chart: zero-error-tokens unit="" title="Compiler messages per mistake, tokens" caption="o200k_base; 21 mistakes that are compile errors in both" -->
![Compiler messages per mistake, tokens](bench/charts/zero-error-tokens.svg)

| | Fledge JSON | Zero text | Zero JSON |
|---|---:|---:|---:|
| median | 83 | 🟢 **72** | 🔴 480 |
| mean | 88 | 🟢 **78** | 🔴 515 |

Zero has `zero explain CODE` (as Fledge's `fledge explain`) and `zero fix --plan --json`, which names a repair kind
(`guard-maybe-payload`, `make-binding-mutable`, `initialize-missing-field`, ...; median 165 tokens) but writes
nothing and gave no concrete edit for any of the mistakes. Zero caught a 32-bit sum of bytes at compile time; in
Fledge it stops with FDG1017 only when the sum passes 2^31 (not with this data), and FDG2005 now warns where a loop
with literal bounds certainly passes it. A byte compared with a text and an unchecked write were Zero-only rows: in
Fledge the first is FDG0006 with a fix, and a failed `write_file` stops the program (FDG1014). Unchecked write:
Fledge now also has `fs.write` / `fs.append`, which return the failure as an error value. Fledge found 1 more
mistake as a run-time error (index past the end; Zero read on silently and printed a wrong report).

**Agent accuracy** ([bench/zero/agent/](bench/zero/agent/), [results.json](bench/zero/agent/results.json)): ten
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
| psum | 🟢 **0.151** | 🟢 **0.149** | 0.154 | 0.156 | 0.22 | 🔴 0.417 | 0.346 | 0.264 | 0.221 | 🟢 **0.15** |
| pmap | 0.104 | 🟢 **0.0347** | 0.0394 | 0.0412 | 🟢 **0.0347** | 0.15 | 🔴 0.224 | 0.105 | 0.0389 | 🟢 **0.0338** |
| pipe | 🔴 28.2 | 18.8 | 6.3 | 🟢 **0.607** | 🟢 **0.615** | 0.832 | 1.02 | 1.61 | 🟢 **0.623** | 12 |
| ptree | 🟢 **0.0429** | 1.35 | 0.558 | 0.321 | 0.124 | 0.163 | 0.344 | 1.66 | 🔴 4.96 | 2.54 |
| psort | 🟢 **0.151** | 0.751 | 0.196 | 0.176 | 0.302 | 0.467 | 🔴 0.869 | 0.379 | 0.215 | 0.219 |
| wcount | 2.16 | 1.42 | 🔴 5.12 | 1.94 | 2.9 | 2.02 | 2.5 | 1.88 | 🟢 **1.04** | 1.1 |
| utree | 0.181 | 0.193 | 🟢 **0.166** | 🟢 **0.165** | 0.193 | 0.257 | 🔴 0.377 | 🔴 0.37 | 0.2 | 0.304 |
| mandelbrot | 0.629 | 🔴 11.1 | 0.222 | 🟢 **0.121** | 1.47 | 0.504 | – | 0.333 | 0.128 | – |
| spectralnorm | 0.0836 | 0.0767 | 🔴 1.15 | 🟢 **0.0519** | 0.207 | 0.205 | – | 0.106 | 0.875 | – |
| fannkuchredux | 0.923 | 1.46 | 1.68 | 🟢 **0.816** | 4.19 | 1.23 | – | 0.9 | 🔴 24.2 | – |

<!-- /parallel -->

- psum adds up Collatz steps, pmap fills an array, pipe sends 2 million small messages through channels, ptree builds trees, psort sorts 50 million numbers, wcount counts words, utree is an uneven tree of tasks. The last rows are tasks of the Benchmarks Game with its published programs.
- Fledge is ahead on trees (its memory comes in regions) and on sorting (a radix sort), and level with C and Rust on psum.
- Fledge is last on pipe: its channels have one lock, and 28 workers fight over it. It is also behind on pmap, where more than 4 threads make it slower, on wcount, and on mandelbrot, where the faster published programs work on several points at once, which the compilers turn into vector code.
- A limit is not a number used: some published programs have one thread (C mandelbrot, C++ spectral-norm, Swift fannkuch-redux) or set four or eight themselves (Go's three).

All thread counts, memory, the scripting languages, the method and its limits: [bench/parallel](bench/parallel/README.md).

## Benchmark index

Every table, with its own README:

- [bench/modules](bench/modules/README.md): every standard module against C, Rust and others, and the interpreters table
- [bench/shaders](bench/shaders/README.md): GPU shaders in Fledge against MSL, WGSL, GLSL, HLSL, Slang and rust-gpu
- [bench/flagship](bench/flagship/README.md): logscope, a full program in Fledge and Rust
- [bench/parallel](bench/parallel/README.md): multithreaded programs in compiled and scripting languages at 1 to 28 threads
- [bench/threads](bench/threads/README.md): parallel loops, spawn, channels
- [bench/generics](bench/generics/README.md): generic code against hand-written code
- [bench/f32](bench/f32/README.md): f32 against f64
- [bench/objc](bench/objc/README.md): calls of Objective-C methods from Fledge and from Objective-C

To get the same tables on your machine: `bench/reproduce.sh` (tool versions, machine info, variance and the
colour marks are explained in [bench/REPRODUCE.md](bench/REPRODUCE.md)).

<!-- real shaders -->
### Real shaders

Fourteen well-known open-source shaders (Sascha Willems' Vulkan samples, the Khronos glTF renderer, AMD FidelityFX CAS and FSR 1, Bevy's bloom, tonemapping and TAA, a GPU prefix sum) ported to Fledge, Slang and Rust (rust-gpu) and run on Metal against the originals, which reach Metal through SPIR-V and SPIRV-Cross. Every port's output matches its original's. GPU time mostly ties, but Fledge loses `easu` (cause not known yet). Passes under 0.2 ms vary between runs. Sources, licences, method and all tables: [bench/shaders/real](bench/shaders/real/README.md).

#### real shaders: GPU time at 4K (compute: the larger size), ms

<!-- chart: real-shaders-gpu-time-big unit=" ms" title="real shaders: GPU time at 4K (compute: the larger size), ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-19, load 10 to 19" -->
![real shaders: GPU time at 4K (compute: the larger size), ms](bench/charts/real-shaders-gpu-time-big.svg)

| | fledge | fledge via SPIR-V | original | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|
| deferred 4K | 0.622 | 0.615 | 0.621 | 0.622 | 0.627 | 0.623 | 0.626 |
| ssao 4K | 🟢 **6.1** | 🟢 **6.09** | 🟢 **6.11** | – | 🟢 **6.1** | 🟢 **6.09** | 🔴 6.67 |
| shadow 4K | 🔴 0.802 | 🟢 **0.794** | 🟢 **0.796** | – | 🟢 **0.783** | 🟢 **0.775** | 🔴 0.803 |
| gltf_pbr 4K | 🟢 **0.815** | 🟢 **0.807** | 🟢 **0.808** | – | 🔴 0.858 | 🟢 **0.816** | 🔴 0.842 |
| cas 4K | 🟢 **0.373** | 🟢 **0.373** | 🟢 **0.371** | 🟢 **0.373** | 🔴 0.381 | 🟢 **0.372** | 🟢 **0.365** |
| easu 4K | 🔴 0.744 | 🔴 0.754 | 0.605 | – | 🟢 **0.471** | 0.719 | 0.728 |
| rcas 4K | 🟢 **0.368** | 🟢 **0.368** | 🟢 **0.365** | – | 🔴 0.378 | 🟢 **0.368** | 🟢 **0.368** |
| bloom_down 4K | 0.233 | 0.235 | 0.234 | – | 0.231 | 0.237 | 0.233 |
| bloom_up 4K | 0.488 | 0.49 | 0.485 | – | 0.489 | 0.489 | 0.49 |
| tonemap 4K | 0.292 | 0.29 | 0.29 | – | 0.292 | 0.29 | 0.291 |
| taa 4K | 0.824 | 0.822 | 0.836 | – | not measured | not measured | not measured |
| scan 16M | 🔴 0.204 | 0.199 | 🟢 **0.192** | – | 🔴 0.206 | 🔴 0.208 | 🔴 0.203 |

#### real shaders: compile time, ms

<!-- chart: real-shaders-compile-time-main unit=" ms" title="real shaders: compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-19, load 10 to 19" -->
![real shaders: compile time, ms](bench/charts/real-shaders-compile-time-main.svg)

| | fledge | fledge via SPIR-V | original | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|
| deferred | 🟢 **13.0** | 15.2 | 72.3 | 30.6 | 145.3 | 146.4 | 🔴 585.0 |
| ssao | 🟢 **13.8** | 🟢 **13.9** | 71.3 | – | 140.7 | 142.5 | 🔴 498.6 |
| shadow | 🟢 **14.5** | 🟢 **14.9** | 70.1 | – | 139.5 | 141.9 | 🔴 507.1 |
| gltf_pbr | 18.7 | 🟢 **16.5** | 75.6 | – | 196.7 | 203.1 | 🔴 585.0 |
| cas | 🟢 **13.0** | 13.5 | 78.9 | 🔴 118.8 | not measured | not measured | not measured |
| easu | 🟢 **13.8** | 15.2 | 🔴 83.8 | – | not measured | not measured | not measured |
| rcas | 🟢 **18.0** | 19.4 | 🔴 86.7 | – | not measured | not measured | not measured |
| bloom_down | 17.8 | 🔴 20.5 | 🟢 **16.7** | – | not measured | not measured | not measured |
| bloom_up | 🔴 22.5 | 🟢 **21.6** | 🟢 **21.0** | – | not measured | not measured | not measured |
| tonemap | 13.9 | 🔴 14.5 | 🟢 **12.2** | – | not measured | not measured | not measured |
| taa | 🔴 19.9 | 19.2 | 🟢 **16.5** | – | not measured | not measured | not measured |
| scan | 🟢 **5.0** | 5.6 | 🟢 **4.9** | – | 122.7 | 127.5 | 🔴 520.3 |

#### real shaders: source, tokens (o200k_base)

<!-- chart: real-shaders-tokens-main unit="" title="real shaders: source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-19, load 10 to 19" -->
![real shaders: source, tokens (o200k_base)](bench/charts/real-shaders-tokens-main.svg)

| | fledge | original | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|
| deferred | 🟢 **400** | 513 | 533 | 🟢 **407** | 🔴 583 |
| ssao | 🟢 **403** | 565 | – | 443 | 🔴 696 |
| shadow | 523 | 636 | – | 🟢 **504** | 🔴 734 |
| gltf_pbr | 1774 | 🔴 3319 | – | 🟢 **1676** | 2288 |
| cas | 669 | 🔴 4965 | 🔴 4873 | 🟢 **641** | 772 |
| easu | 2280 | 🔴 3516 | – | 2263 | 🟢 **2187** |
| rcas | 692 | 🔴 2078 | – | 🟢 **632** | 756 |
| bloom_down | 706 | 🔴 1072 | – | 🟢 **637** | 803 |
| bloom_up | 🟢 **310** | 🔴 500 | – | 341 | 412 |
| tonemap | 1005 | 🔴 1423 | – | 🟢 **959** | 1205 |
| taa | 🟢 **1743** | 🔴 2169 | – | 🟢 **1780** | 🟢 **1772** |
| nbody | 🟢 **371** | 402 | 487 | 🟢 **376** | 🔴 521 |
| cloth | 🟢 **1010** | 🔴 1238 | – | 🟢 **987** | 1191 |
| scan | 🟢 **912** | 🔴 1329 | – | 🟢 **896** | 1087 |

<!-- /real shaders -->

## Shaders

`fledge shader` turns Fledge into Metal Shading Language or SPIR-V. Five classic shaders were written in Fledge and by hand in MSL, WGSL, GLSL, HLSL, Slang and Rust (rust-gpu), and run on Metal on the same inputs (Apple M3 Ultra). Every result matches the hand-written MSL. Full tables, method and the remaining charts: [bench/shaders](bench/shaders/README.md).

### GPU time, ms

![shaders: GPU time, ms](bench/charts/shaders-gpu-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **0.338** | 🟢 **0.337** | 🟢 **0.339** | 🔴 0.662 | 🟢 **0.339** | 🟢 **0.34** | 0.414 | 🟢 **0.337** | 🟢 **0.339** |
| mandel | 0.343 | 🟢 **0.341** | 0.343 | 🔴 0.48 | 🟢 **0.339** | 0.343 | 0.343 | 🟢 **0.331** | 0.344 |
| pbr | 🟢 **0.0572** | 🟢 **0.057** | 🟢 **0.0576** | 🟢 **0.0567** | 🔴 0.0584 | 🟢 **0.0574** | 🟢 **0.0564** | 🟢 **0.057** | 🟢 **0.0567** |
| reduce | 0.159 | 0.161 | 🔴 0.163 | 🟢 **0.153** | 🟢 **0.152** | 🔴 0.163 | 🔴 0.162 | 0.16 | 🔴 0.167 |
| particles | 0.374 | 0.374 | 0.375 | 0.377 | 0.373 | 0.375 | 0.372 | 0.372 | 0.378 |

### compile time, ms

![shaders: compile time, ms](bench/charts/shaders-compile-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| blur | 5.6 | 🟢 **5.2** | 99.3 | 5.8 | 61.9 | 20.9 | 126.8 | 129.0 | 🔴 506.3 |
| mandel | 5.5 | 🟢 **5.0** | 27.8 | 5.5 | 60.9 | 20.2 | 118.2 | 121.9 | 🔴 456.4 |
| pbr | 6.0 | 🟢 **5.7** | 29.9 | 🟢 **5.8** | 123.6 | 40.3 | 133.7 | 136.4 | 🔴 481.5 |
| reduce | 5.2 | 🟢 **4.8** | 27.5 | 5.6 | 61.8 | 19.8 | 114.4 | 117.1 | 🔴 453.2 |
| particles | 5.3 | 🟢 **4.7** | 26.3 | 5.5 | 61.0 | 20.1 | 115.4 | 118.5 | 🔴 828.3 |

### source, tokens (o200k_base)

![shaders: source, tokens (o200k_base)](bench/charts/shaders-tokens.svg)

| | fledge | msl | wgsl | glsl | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **204** | 257 | 283 | 260 | 259 | 242 | 🔴 362 |
| mandel | 🟢 **191** | 237 | 277 | 244 | 219 | 229 | 🔴 326 |
| pbr | 🟢 **637** | 🔴 758 | 🔴 771 | 692 | 671 | 687 | 🔴 779 |
| reduce | 🟢 **104** | 134 | 172 | 145 | 126 | 127 | 🔴 223 |
| particles | 🟢 **163** | 204 | 227 | 191 | 180 | 187 | 🔴 274 |

Compile time is one call of each compiler; for MSL that is `xcrun metal -c`, which also optimizes to AIR, so it is not the same work; for rust-gpu it is the whole builder process (cargo, rustc and the rust-gpu backend) after the source is touched. Fledge has the fewest tokens in every shader; Slang and HLSL come closest. Slang (2026.24.1), straight to MSL or through SPIR-V, and rust-gpu (0.11.0, through SPIR-V and SPIRV-Cross) run as fast as the hand-written MSL, except Slang's own MSL in `blur` (22% slower); slangc takes about 120 ms and rust-gpu about 0.5 s per shader, against about 5 ms for `fledge shader`.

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

Version 1.0. Memory is freed by regions the compiler finds (loop rounds, also those that keep values in older data, and functions), without a collector or pauses; see spec/memory.md.

Compatibility: what 1.x promises not to break (language, standard modules, the command line and its JSON, FDG
codes), what is experimental, deprecation and editions are in [COMPATIBILITY.md](COMPATIBILITY.md)
(`fledge spec compatibility`); the list of stable and experimental parts is `fledge spec stability`.

Licence: MIT ([LICENSE](LICENSE)). The work of others in Fledge is listed in [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES);
what a program you build has to carry is `fledge spec licenses` ([spec/licenses.md](spec/licenses.md)).
