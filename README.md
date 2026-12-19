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

Each chart shows the same programs written in every language; shorter time, less memory and fewer tokens are better, so
lower is better. The number beside a language is its average against Fledge = 1: 2.00x means twice as much.

<!-- summary -->

### Compilers

Programs built with `fledge build --release`, against other compiled languages.

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-cpu-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-compilers-cpu-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-cpu-dark.svg">
  <img alt="Compilers, run time, 17 tests. Average, Fledge = 1: Rust 1.25x, Go 1.50x, Zig fast 1.59x, C++ 1.64x, C 1.70x, Java 2.00x, Zig 2.01x, Swift 2.03x, Kotlin 2.53x, C# 2.66x." src="bench/charts/summary-compilers-cpu.svg">
 </picture>
</a>

On the same 10 tests Zig fast takes 0.87 of Zig's time. \* pipe was measured before batch 3, the changes of 19 December to Fledge; it is being measured again.

<details><summary><b>GPU</b>: GPU time of shaders</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-gpu-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-compilers-gpu-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-gpu-dark.svg">
  <img alt="Compilers, GPU time of shaders, 5 tests. Average, Fledge = 1: GLSL 0.99x, HLSL 1.00x, MSL 1.00x, rust-gpu 1.01x, Slang 1.04x, WGSL 1.21x." src="bench/charts/summary-compilers-gpu.svg">
 </picture>
</a>

The languages are shader languages here. Every version gives the same output. Only the five small shaders: the ports of real shaders are to be measured again.

</details>

<details><summary><b>Memory</b>: peak memory</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-memory-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-compilers-memory-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-compilers-memory-dark.svg">
  <img alt="Compilers, peak memory, 17 tests. Average, Fledge = 1: C 0.77x, Zig 0.88x, Rust 0.88x, Zig fast 0.96x, C++ 1.02x, Swift 1.46x, Go 1.61x, C# 4.87x, Java 6.67x, Kotlin 8.93x." src="bench/charts/summary-compilers-memory.svg">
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
  <img alt="Compilers, size of the source, 17 tests. Average, Fledge = 1: C# 1.18x, Kotlin 1.19x, Rust 1.22x, Java 1.25x, Swift 1.48x, Go 1.48x, C++ 1.67x, C 1.94x, Zig 2.21x, Zig fast 2.42x." src="bench/charts/summary-compilers-tokens.svg">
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
  <img alt="Interpreters, run time, 18 tests. Average, Fledge run = 1: Fledge interp 2.80x, Bun 2.87x, LuaJIT 3.38x, PyPy 4.29x, Node.js 5.01x, PHP 7.66x, PHP JIT 8.46x, Ruby 15x, Lua 16x, Python 18x." src="bench/charts/summary-interpreters-cpu.svg">
 </picture>
</a>

On the same 11 tests PyPy takes 0.17 of Python's time, PHP JIT takes 0.73 of PHP's time. \* pipe was measured before batch 3, the changes of 19 December to Fledge; it is being measured again.

<details><summary><b>Memory</b>: peak memory</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-memory-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-interpreters-memory-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-memory-dark.svg">
  <img alt="Interpreters, peak memory, 18 tests. Average, Fledge run = 1: Fledge interp 0.99x, LuaJIT 1.06x, Lua 1.18x, Python 2.21x, Ruby 2.65x, PHP 3.29x, PHP JIT 3.32x, PyPy 4.20x, Bun 4.79x, Node.js 5.51x." src="bench/charts/summary-interpreters-memory.svg">
 </picture>
</a>

</details>

<details><summary><b>Tokens</b>: size of the source</summary>

<a href="bench/README.md">
 <picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-tokens-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="bench/charts/summary-interpreters-tokens-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="bench/charts/summary-interpreters-tokens-dark.svg">
  <img alt="Interpreters, size of the source, 18 tests. Average, Fledge run = 1: PyPy 0.78x, Ruby 0.79x, Python 0.92x, Fledge interp 1.00x, Lua 1.06x, LuaJIT 1.06x, PHP JIT 1.18x, Node.js 1.36x, Bun 1.36x, PHP 1.62x." src="bench/charts/summary-interpreters-tokens.svg">
 </picture>
</a>

</details>

No GPU chart: these languages have no programs for the GPU, so there is nothing to compare.

<!-- /summary -->

All tables, the method, and the rows where Fledge loses: [bench](bench/README.md).

## Status

Version 1.0. Memory is freed by regions the compiler finds (loop rounds, also those that keep values in older data, and functions), without a collector or pauses; see spec/memory.md.
