<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/fledge-logo-white.svg">
    <img alt="Fledge" src="assets/logo/fledge-logo.svg" width="360">
  </picture>
</p>

# Fledge

One language for game logic, scripts, tools and shaders.

I write [AIVERSE](https://t.me/aiverseengine), a game engine. The obvious choice for an engine is C++, with Lua for scripts and hot
reload. But Lua is slow, C++ takes long to compile, and the shaders are in HLSL, GLSL and MSL on top. So why not write all of it in
one language?

**The goal:** a language that costs AI agents fewer tokens, runs faster than C, C++, Rust and Go, compiles faster than all of them, and
can be interpreted too. What used to be Lua and C++ is then written once.

<!-- goal -->
Today, in preliminary numbers: on average C++ takes 2.54 times Fledge's run time, C 2.53, Rust 2.01 and Go 2.45. Compiling is not there yet: an optimised build of 3,000 lines takes 418 ms, in C 200 ms and in Rust 686 ms. More in [Benchmarks](#benchmarks).
<!-- /goal -->

You can use Fledge on its own, without AIVERSE. **Fledge 1.0 is in preview.**
Build it from source until the [release checks](release-1.0-rev2/ROADMAP-1.0.md) pass.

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

fn main() {
	print(total([Item { name: "tea", price: 1.5 }, Item { name: "cake", price: 3.0 }]))
}

test "total adds prices" {
	assert total([Item { name: "tea", price: 1.5 }])==1.5
}
```

## What it has

Only the core of the language is stable in 1.0; the standard modules, the command line and the C ABI are experimental too. Parts marked *experimental* may still change in 1.x. `fledge spec stability` lists them all ([spec/stability.md](spec/stability.md)).

**The language**

- **Compiler and interpreter in one.** `fledge build --release` makes a native program through clang or gcc. `fledge run` compiles in
  memory and runs at once, for quick rounds of work; `fledge run --interpret` runs without making machine code.
- **Errors are JSON, many with a ready fix.** `fledge fix` applies the fixes, also for habits from other languages such as
  `let mut`, a `;` at the end of a line or a missing `return`.
- **Short forms for small programs.** A file without `fn main` is a script: its statements run in order. `fn sq(x: int) -> int = x*x` is a
  function of one value, and `c ? a : b` chooses between two ([spec/short.md](spec/short.md)).
- **Sized numbers.** `int` has 32 bits and stops on overflow instead of giving a wrong result; there are types from `u8` to `u128`
  and `f32`, `f64`.
- **No garbage collector.** The compiler finds when memory can be freed ([spec/memory.md](spec/memory.md)).
- **Tests are part of the language.** A failed `assert` reports both values. *Experimental:* property tests
  ([spec/modules/prop.md](spec/modules/prop.md)) and contracts, which say what a function needs and promises ([spec/contracts.md](spec/contracts.md)).
  Fledge itself is tested with random programs that must give the same in `run`, the interpreter and release builds ([tools/fuzz.py](tools/fuzz.py)).
- **Standard modules are built in**: files, JSON, HTTP, SQLite, regular expressions, images, time and more ([list](spec/modules/README.md)).
  `extern fn` calls C libraries directly ([spec/modules/c.md](spec/modules/c.md)); [std/README.md](std/README.md) says how to add a module.

**Where it runs**

- **macOS, Linux and Windows.** *Experimental:* iOS and Android ([spec/mobile.md](spec/mobile.md)), the browser and other WebAssembly
  hosts ([spec/wasm.md](spec/wasm.md)), where the smallest program is 15 KB, 6 KB gzipped.
- **Shaders** (*experimental*). GPU functions in the same language, from one source for Metal, Vulkan (SPIR-V), Direct3D 12 (HLSL),
  WebGPU (WGSL), WebGL2 and OpenGL ES. They run on the CPU too, so a test can check them. Not every target has every feature:
  WebGL2, for example, has no compute shaders ([spec/shaders.md](spec/shaders.md)).
- **Graphics APIs** (*experimental*): bindings for Vulkan, WebGL2 and WebGPU, Metal through Objective-C, and Direct3D 12 through
  bindings that `fledge bind` writes from Microsoft's metadata ([examples](examples), [spec/bind.md](spec/bind.md)).
- **Inside C and C++ programs** (*experimental*). Fledge as the script language: the host decides what a script may
  reach, with limits on memory, steps and time for each call
  ([spec/embedding.md](spec/embedding.md)).

**For larger programs**

- **Hot reload** (*experimental*). `fledge watch --hot` puts changed functions into the running program. Other changes, for example to
  a struct or a parameter list, start it again ([spec/hot.md](spec/hot.md)).
- **Threads** (*experimental*). `parallel for`, `spawn` and channels. The compiler refuses many programs in which two threads
  change the same data. That check is tested, not proven, so threads stay a preview in 1.0; C code that you call is not checked ([spec/concurrency.md](spec/concurrency.md)).
- **Packages** (*experimental*). Git repositories with locked versions. A package declares what its code does outside itself (files,
  network, C code), and code that does more does not compile. C code is not limited. See the [package index](https://chromealex.github.io/fledge-index/)
  and [the package guide](spec/packages.md).

**Tools**

- `check`, `fix`, `fmt`, `test`, `explain`, and `outline`, which prints the headers of a file so that nobody has to read all of it.
- *Experimental:* `init`, `doctor`, `lint`, `test --coverage`, a debugger ([spec/debugging.md](spec/debugging.md)), and the language
  server `fledge lsp` with a VS Code extension and setups for Neovim, Helix and others ([spec/editors.md](spec/editors.md)).
- **For agents:** the whole language fits in one prompt, `fledge spec` prints it ([SPEC.md](SPEC.md)). Copy the folder
  [skills/fledge](skills/fledge/SKILL.md) into your agent's skills to give it the loop of check, fix and test.

## What it gives AIVERSE

- One language instead of C++ for the engine, Lua for scripts and HLSL, GLSL and MSL for shaders.
- Shaders written once for all graphics APIs. A check on a sample of AIVERSE's real shaders is under way.
- A replacement for Lua with types, hot reload and a sandbox.
- A parallel ECS: systems run as a graph of jobs on all cores ([bench/jobs](bench/jobs/README.md)).
- A skill for agents that comes with the language.
- Signed Q16.16 and Q32.32 fixed-point numbers with saturating arithmetic ([fixed](spec/modules/fixed.md), experimental).

AIVERSE (version 6.0) starts moving to Fledge after Fledge 1.0.

## Install

There are no prebuilt downloads yet; Fledge is built from source. You need git, Rust ([rustup](https://rustup.rs)) and
a C compiler (`xcode-select --install` on macOS, `apt install clang` on Debian and Ubuntu, MinGW-w64 on Windows, see the notes below):

```
git clone https://github.com/chromealex/fledge
cd fledge
cargo build --release
target/release/fledge --version
```

rustup takes the version of Rust from `rust-toolchain.toml`; another version builds Fledge too, but on macOS `fledge run` then needs more memory (its order of functions, `tools/fledge.order`, does not apply).

Linux: the C compiler is GCC 11 or clang 14 at least, and the system has glibc 2.34 or newer (Ubuntu 22.04, Debian 12, RHEL 9).

Then put `target/release/fledge` on your PATH: it carries the runtime and the standard modules. (`fledge run --interpret`
starts `fledge-interp` from the same folder, which takes less memory; without that file it works too.) `check`, `fix`, `test`
and `run` need nothing else; `build` uses the C compiler. Tested on Linux, macOS and Windows, each on x64 and arm64
([CI](.github/workflows/ci.yml)). Changes: [CHANGELOG.md](CHANGELOG.md).

<details><summary>Notes on macOS, Windows and release builds</summary>

macOS: the `fledge` binaries need macOS 11.0 or later, on Apple silicon and Intel. Tested on macOS 15; macOS 11 to 14 are
supported by design but untested. Which macOS the programs you build need: `fledge spec tools`.

Windows: Fledge uses MinGW-w64 gcc (MSYS2, winlibs, or the one on GitHub runners) for C, and Rust's GNU toolchain:
`rustup override set 1.99.1-x86_64-pc-windows-gnu` in the clone (the version of `rust-toolchain.toml`), with gcc (binutils 2.38 or newer, 2022) on PATH. On ARM64: Rust `1.99.1-aarch64-pc-windows-gnullvm`; MSYS2 CLANGARM64
with `pacman -S mingw-w64-clang-aarch64-clang mingw-w64-clang-aarch64-gcc-compat`, its `bin` on PATH; and the variables `CC_...`, `AR_...` and
`CARGO_TARGET_..._LINKER` as [CI sets them](.github/actions/windows-arm64/action.yml). Builds write NAME.exe. The tests run in Git Bash.
Differences: `/dev/null` means NUL; arguments and paths are UTF-8 (Windows cannot pass bytes that are not).
Known limit of 1.0 on x64: gcc of MinGW-w64 reads thread variables through a function call, so programs that call small functions or
make small values very often can take several times as long as on Linux. gcc there, and clang on Linux, work out functions such as
`math.tan` and `math.sin` of a constant themselves, so the last digit in a release build can differ from `fledge run`.
On Windows `build --release` of a program with hundreds of files can fail with "os error 206": set `FLEDGE_CACHE=C:\f`, a short path.
On Windows `link "z"`, also that of the module `zip`, does not find `zlib1.dll`: put a copy named `libz.dll` next to the program or on PATH.

`--release --native` builds for the processor of this machine only. `--release --emit-c out.c` also keeps the generated C. Long sorts, and in release builds long loops in `map`, `filter`, `sum` and the like, use all cores; the environment variable `FLEDGE_THREADS` sets the number of threads, and 1 turns this off. A few hot loops of the runtime and the standard modules (find, split and replace on texts, regex prefilters, base64 and hex) have hand-written vector code for ARM64 (NEON) and x86-64 (SSE2, AVX2 when the processor has it), chosen when the program starts; `FLEDGE_NO_ASM=1` runs the plain C instead.
`build --release` compiles its C in parts on all cores and keeps the object files in `~/Library/Caches/fledge` (macOS) or `$XDG_CACHE_HOME/fledge`, so building again after a small change is quick; `FLEDGE_CACHE` sets another folder, `FLEDGE_CACHE=off` keeps nothing.

</details>

## Quick start

```
fledge init shop
cd shop
fledge run main.fdg
fledge test main.fdg
fledge build --release main.fdg -o shop
./shop
```

`fledge init` writes a small program with a function and a test, and short rules for coding agents. On Windows the last line is
`.\shop.exe`.

## Benchmarks

Each chart has the programs side by side and the measured values on a log scale; lower is better. The versions in all
languages give the same output. The number beside a language is its average against Fledge = 1: 2.00x means twice as much. Where a
language has fewer programs, the chart says how many, and the average counts only those.

<!-- summary -->

**1.0 itself was measured on Windows:** [all tables of 1 January 2027](bench/windows/README.md), on a Core i9-14900K. Do not compare them with the charts below.

**The numbers in the charts are preliminary.** They were measured from 18 to 24 December 2026 with builds of Fledge before 1.0, not with 1.0 itself, on an Apple M3 Ultra while other programs were running. See each chart for dates. Earlier runs can be wrong by about 0.1 s ([why](bench/README.md#the-clock-of-macos)), which reaches the averages too. A full run on a quiet machine is planned after 1.0.

### Compilers

Programs built with `fledge build --release`, against other compiled languages.

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-cpu-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-compilers-cpu-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-cpu-dark.svg">
  <img alt="Compilers, run time, 17 tests. Average, Fledge = 1: Zig 1.97x, Rust 2.01x, Go 2.45x, Zig fast 2.47x, C 2.53x, C++ 2.54x, Java 3.09x, Swift 3.18x, Kotlin 3.88x, C# 4.14x." src="bench/charts/summary-compilers-cpu.svg">
 </picture>
</a>

On the same 10 tests Zig fast takes 0.87 of Zig's time.

<details><summary><b>Compile</b>: time to build</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-compile-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-compilers-compile-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-compile-dark.svg">
  <img alt="Compilers, time to build one program, 4 tests. Average, Fledge = 1: C 1.11x, Rust 2.56x, Go 3.00x, C++ 5.88x, C# 7.79x, Java 9.58x, Swift 27x, Kotlin 36x, Zig 40x." src="bench/charts/summary-compilers-compile.svg">
 </picture>
</a>

One program of about 3,000 lines, written in every language; the programs of the other charts are still to be measured. The average is over the kinds of build. Others are faster at an optimised build: Fledge takes 418 ms, C 200. Others are faster at an optimised build after a change in one file: Fledge takes 398 ms, C 123 and Rust 204.

</details>

<details><summary><b>GPU</b>: GPU time and compile time of shaders</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-gpu-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-compilers-gpu-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-gpu-dark.svg">
  <img alt="Compilers, GPU time of shaders, 5 tests. Average, Fledge = 1: MSL 0.99x, HLSL 0.99x, GLSL 1.00x, rust-gpu 1.00x, Slang 1.04x, WGSL 1.24x." src="bench/charts/summary-compilers-gpu.svg">
 </picture>
</a>

The languages are shader languages here. Every version gives the same output. Only the five small shaders: the ports of real shaders are to be measured again.

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-gpu_compile-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-compilers-gpu_compile-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-gpu_compile-dark.svg">
  <img alt="Compilers, compile time of shaders, 5 tests. Average, Fledge = 1: WGSL 0.79x, HLSL 4.22x, MSL 6.72x, GLSL 13x, Slang 22x, rust-gpu 83x." src="bench/charts/summary-compilers-gpu_compile.svg">
 </picture>
</a>

MSL is compiled further than the others, to Apple's AIR; rust-gpu runs cargo and rustc.

</details>

<details><summary><b>Memory</b>: peak memory</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-memory-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-compilers-memory-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-memory-dark.svg">
  <img alt="Compilers, peak memory, 17 tests. Average, Fledge = 1: C 0.81x, Zig 0.89x, Rust 0.93x, Zig fast 1.03x, C++ 1.08x, Swift 1.55x, Go 1.75x, C# 5.22x, Java 7.15x, Kotlin 9.57x." src="bench/charts/summary-compilers-memory.svg">
 </picture>
</a>

On the same 10 tests Zig fast takes 0.92 of Zig's memory.

</details>

<details><summary><b>Tokens</b>: size of the source</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-tokens-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-compilers-tokens-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-tokens-dark.svg">
  <img alt="Compilers, size of the source, 17 tests. Average, Fledge = 1: C# 1.24x, Kotlin 1.25x, Rust 1.28x, Java 1.32x, Swift 1.55x, Go 1.55x, C++ 1.75x, C 2.05x, Zig 2.44x, Zig fast 2.55x." src="bench/charts/summary-compilers-tokens.svg">
 </picture>
</a>

</details>

### Interpreters

Programs run from source with `fledge run` (compiled in memory) and `fledge run --interpret`.

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-cpu-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-interpreters-cpu-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-cpu-dark.svg">
  <img alt="Interpreters, run time, 18 tests. Average, Fledge run = 1: Fledge interp 2.91x, LuaJIT 3.38x, Bun 3.93x, PyPy 4.29x, Node.js 6.86x, PHP JIT 8.46x, PHP 10x, Ruby 15x, Lua 16x, Python 25x." src="bench/charts/summary-interpreters-cpu.svg">
 </picture>
</a>

On the same 11 tests PyPy takes 0.17 of Python's time, PHP JIT takes 0.73 of PHP's time.

<details><summary><b>Memory</b>: peak memory</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-memory-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-interpreters-memory-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-memory-dark.svg">
  <img alt="Interpreters, peak memory, 18 tests. Average, Fledge run = 1: Fledge interp 1.05x, LuaJIT 1.06x, Lua 1.18x, Python 2.21x, Ruby 2.65x, PHP 3.29x, PHP JIT 3.32x, PyPy 4.20x, Bun 5.11x, Node.js 5.87x." src="bench/charts/summary-interpreters-memory.svg">
 </picture>
</a>

</details>

<details><summary><b>Tokens</b>: size of the source</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-tokens-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-interpreters-tokens-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-tokens-dark.svg">
  <img alt="Interpreters, size of the source, 18 tests. Average, Fledge run = 1: PyPy 0.85x, Ruby 0.86x, Python 0.97x, Fledge interp 1.00x, Lua 1.16x, LuaJIT 1.16x, PHP JIT 1.29x, Node.js 1.43x, Bun 1.43x, PHP 1.70x." src="bench/charts/summary-interpreters-tokens.svg">
 </picture>
</a>

</details>

No GPU chart: these languages have no programs for the GPU, so there is nothing to compare.

<!-- /summary -->

### In numbers

<!-- numbers -->

- **Run time, compiled.** Fledge is the fastest on average over 17 programs; next is Zig with 1.97 times its time. Another language is faster in 2 of them. ([bench/summary.json](bench/summary.json))
- **Run time, run from source.** Fledge is the fastest on average over 18 programs; next is LuaJIT with 3.38 times its time. Another language is faster in 1 of them. That is `fledge run`, which compiles in memory; `fledge run --interpret` is ahead of Bun (2.91 against 3.93 over 18) and level with LuaJIT (3.37 against 3.38 over 11). ([bench/summary.json](bench/summary.json))
- **Tokens**, which an agent reads and writes. Fledge has the shortest source on average over 17 programs; next is C# with 1.24 times its tokens. Another language is shorter in 4 of them. ([bench/summary.json](bench/summary.json))
- **Tokens, against languages that run from source.** On average over 18 programs, with Fledge = 1: Ruby 0.86 (over 11), Python 0.97, Lua 1.16 (over 11), Node.js 1.43, PHP 1.70. Another language is shorter in 10 of them. ([bench/summary.json](bench/summary.json))
- **Memory.** On average over 17 programs, with Fledge = 1: C 0.81, Zig 0.89 (over 10), Rust 0.93, Zig fast level, C++ 1.08, Swift 1.55, Go 1.75, C# 5.22, Java 7.15, Kotlin 9.57. Another language is better in 9 of them. ([bench/summary.json](bench/summary.json))
- **Parallel ECS.** 64 systems over 100,000 entities on an M3 Ultra: 0.72 s on 28 cores, 0.4 s on one thread. On 28 cores Rust with rayon takes 1.7 s, C++ with a task graph written by hand 1.34 s. ([bench/jobs/README.md](bench/jobs/README.md))
- **Checking.** `fledge check` takes 16 ms for a program of about 750 lines, `cargo check` 176 ms for the same program in Rust ([bench/flagship/README.md](bench/flagship/README.md)). A generated program of a million lines takes 1.73 s ([bench/scale/README.md](bench/scale/README.md)).
- **Building.** A program of 3,000 lines: debug build 63 ms, in C 122, in Rust 287; optimised build 418 ms, in C 200, in Rust 686; the same after a change in one file 398 ms, in C 123, in Rust 204. ([bench/README.md](bench/README.md))
- **Shaders.** Five small shaders written by hand in Metal's language need 0.99 times the GPU time of the Fledge ones. Fledge compiles one to Metal code in 5 to 5 ms. ([bench/shaders/README.md](bench/shaders/README.md))

<!-- /numbers -->

Every table and how it was measured: [bench/README.md](bench/README.md). Every row where Fledge loses, by name:
[bench/LOSSES.md](bench/LOSSES.md).

## Status

Version 1.0 is being finished. The compiler is written in Rust; one written in Fledge is planned for 1.1.

Compatibility: what 1.x promises not to break (the core of the language and FDG codes; the standard modules, the
command line and the C ABI are experimental in 1.0), what is experimental, deprecation and editions are in [COMPATIBILITY.md](COMPATIBILITY.md)
(`fledge spec compatibility`); the list of stable and experimental parts is `fledge spec stability`.

Licence: MIT ([LICENSE](LICENSE)). The work of others in Fledge is listed in [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES);
what a program you build has to carry is `fledge spec licenses` ([spec/licenses.md](spec/licenses.md)).
