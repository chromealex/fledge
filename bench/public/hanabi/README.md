# hanabi1224/Programming-Language-Benchmarks

[Programming-Language-Benchmarks](https://github.com/hanabi1224/Programming-Language-Benchmarks)
(programming-language-benchmarks.vercel.app). Most of its tasks are the Benchmarks Game's (bench/public/clbg);
taken here are the ones it adds that no other suite here covers:

- **nsieve**: sieve of Eratosthenes for 10000·2^m, 2^(m-1), 2^(m-2);
- **merkletrees**: binary trees whose node hashes are the sums of their children's, built and hashed many times;
- **lru**: an LRU cache fed by two linear congruential generators, counting hits and misses;
- **coro-prime-sieve**: the concurrent prime sieve of the Go tour, a chain of tasks joined by channels.

Not taken: edigits (big-integer e, like pidigits, which Fledge does through GMP), json-serde (bench/modules has
json), http-server (TechEmpower here), secp256k1 (needs a big-integer library in every language).

## Source

- https://github.com/hanabi1224/Programming-Language-Benchmarks, commit
  `ad18b203dd1769724f4eea94fc3ac1e99f6593e0` (2025-07-31), cloned to `upstream/` (not in git).
- The programs of the four tasks for the languages here are copied to `programs/<task>/` unchanged but for line ends
  (the repository has CRLF). Expected outputs (the suite's unit tests) in `expected/`.
- Licence: MIT, Copyright (c) 2020 hanabi1224 (`LICENSE`).

## Columns and builds

Every program the suite lists for a language (`bench/bench_<lang>.yaml`) is built and checked; each table cell is
the fastest of them, and `results.json` notes which (`program`). Builds follow the suite's settings for linux, with
`-march=broadwell` replaced by `-mcpu=native` (Apple M3):

| | here | suite |
|---|---|---|
| C, C++ | clang -O3 -fomit-frame-pointer -mcpu=native (C++: -std=c++20) | the same with -march=broadwell, -fopenmp, -static-libstdc++ |
| Rust | cargo release, lto, codegen-units 1, -C target-cpu=native (`rust/Cargo.toml`: the crates the programs use) | the same |
| Go | go build | the same |
| Java | OpenJDK 27, --enable-preview --add-modules jdk.incubator.vector | OpenJDK 21 |
| C# | .NET 10, dotnet build -c Release (`csharp/app.csproj`) | .NET 9, publish single file |
| Node.js, Bun | node --stack-size=10000, bun | node |
| Python, PyPy | python3 -OO, pypy3 | python3 -OO, pypy |
| Ruby | ruby --yjit -W0 | ruby -W0 (and --yjit) |
| Lua, PHP | lua 5.5, php with the tracing JIT | lua, php -dopcache.enable=1 |

Not run: Zig (the suite's programs are written for an older Zig and do not build with Zig 0.17), Swift and Kotlin
(no programs for these tasks), and the languages not installed here (Crystal, D, Nim, OCaml, V, Odin, Julia, ...).

## Fledge ports

`fdg/`: the same steps as the suite's programs.

- nsieve: `[bool]` sieve as in `1.c`.
- merkletrees: one struct `Node` with optional children and an optional hash, as `1.go`'s leaf and node types.
- lru: the library's LRU cache (`collections.lru`), as the Go and Python programs use their libraries' ordered maps;
  the generator is the suite's 32-bit LCG.
- coro-prime-sieve: `spawn` and `channel(1)` as `1.go`. Fledge tasks are OS threads, not coroutines, so 1000
  filters are 1000 threads; the compiled table uses the suite's smaller size, 1000, for every language.

Sizes: the larger of the suite's two test inputs for the compiled table, the smaller for interpreters; the unit test
inputs in `tests/public.sh`.

## Results

<!-- results -->

Not measured yet.

<!-- /results -->
