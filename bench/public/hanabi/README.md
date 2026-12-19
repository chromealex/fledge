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

**Measured under load** (other jobs ran on the machine; load average in the last table): to be re-measured on an idle machine. Single runs can be wrong by 50 to 120 ms: [the clock of macOS](../../README.md#the-clock-of-macos).

### compiled: run time, seconds

<!-- chart: public-hanabi-compiled-time unit=" s" title="hanabi1224 Programming-Language-Benchmarks, compiled: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 23-89, best of 5, measured under load" -->
![hanabi1224 Programming-Language-Benchmarks, compiled: run time, seconds](../../charts/public-hanabi-compiled-time.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nsieve 12 | 🟢 **0.274** | 0.313 | 🟢 **0.269** | 0.369 | 0.288 | 0.282 | 🔴 0.467 | 0.308 |
| merkletrees 17 | 🟢 **0.12** | 0.229 | – | – | 🔴 1.33 | 0.54 | 0.287 | 0.449 |
| lru 1000 3000000 | 0.126 | 0.147 | – | – | 🟢 **0.0949** | 0.233 | – | 🔴 0.4 |
| coro-prime-sieve 1000 | 31.9 | 🔴 34.8 | – | – | 0.0566 | 🟢 **0.0503** | 0.962 | 2.22 |

### compiled: peak memory, MB

<!-- chart: public-hanabi-compiled-memory unit=" MB" title="hanabi1224 Programming-Language-Benchmarks, compiled: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 23-89, best of 5, measured under load" -->
![hanabi1224 Programming-Language-Benchmarks, compiled: peak memory, MB](../../charts/public-hanabi-compiled-memory.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nsieve 12 | 40.3 | 40.3 | 69.5 | 🟢 **6.1** | 69.7 | 73.2 | 104 | 🔴 110 |
| merkletrees 17 | 50.2 | 50.2 | – | – | 🟢 **32** | 38 | 🔴 507 | 339 |
| lru 1000 3000000 | 37.9 | 37.8 | – | – | 🟢 **1.5** | 4.1 | – | 🔴 44.8 |
| coro-prime-sieve 1000 | 39.8 | 39.9 | – | – | 🟢 **3.3** | 7.6 | 🔴 95.5 | 86.7 |

### interpreters: run time, seconds

**The Ruby column is not right, its times are too slow.** It was measured on 18 December 2026 with an x86-64 Ruby 3.4.2, which this Mac translates with Rosetta; all other languages ran as ARM64 programs. It will be measured again before 1.0.

<!-- chart: public-hanabi-interp-time unit=" s" title="hanabi1224 Programming-Language-Benchmarks, interpreters: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 23-89, best of 5, measured under load" -->
![hanabi1224 Programming-Language-Benchmarks, interpreters: run time, seconds](../../charts/public-hanabi-interp-time.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | PHP |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nsieve 10 | 0.3 | 🟢 **0.0633** | – | – | 1.24 | 0.401 | 🔴 5.86 | – | – |
| merkletrees 15 | 0.73 | 🟢 **0.0607** | 0.117 | 0.0689 | 🔴 6.32 | 0.236 | 2.72 | 1.71 | 0.333 |
| lru 100 500000 | 0.275 | 🟢 **0.0435** | 0.283 | 0.211 | 🔴 0.417 | 0.159 | 0.342 | – | – |
| coro-prime-sieve 1000 | 🔴 35.9 | 30.6 | 0.202 | 🟢 **0.0737** | 0.541 | – | 0.316 | – | – |

### interpreters: peak memory, MB

**The Ruby column is not right, its times are too slow.** It was measured on 18 December 2026 with an x86-64 Ruby 3.4.2, which this Mac translates with Rosetta; all other languages ran as ARM64 programs. It will be measured again before 1.0.

<!-- chart: public-hanabi-interp-memory unit=" MB" title="hanabi1224 Programming-Language-Benchmarks, interpreters: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 23-89, best of 5, measured under load" -->
![hanabi1224 Programming-Language-Benchmarks, interpreters: peak memory, MB](../../charts/public-hanabi-interp-memory.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | PHP |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nsieve 10 | 🟢 **14.4** | 16 | – | – | 🔴 323 | 136 | 157 | – | – |
| merkletrees 15 | 🔴 398 | 🟢 **18.9** | 78.3 | 62.1 | 53.5 | 105 | 40.2 | 50.8 | 42.4 |
| lru 100 500000 | 🟢 **11.2** | 12.3 | 40.2 | 🔴 61.4 | 18.4 | 39.1 | 18.8 | – | – |
| coro-prime-sieve 1000 | 🔴 147 | 118 | 51.1 | 35.6 | 36.5 | – | 🟢 **30.2** | – | – |

### System load during the runs

| task | started | load before | load after |
|---|---|---:|---:|
| nsieve | 2026-12-18 17:53 | 46.7 | 47.2 |
| merkletrees | 2026-12-18 17:55 | 🔴 41.0 | 🟢 **24.2** |
| lru | 2026-12-18 17:57 | 🟢 **22.7** | 🔴 36.7 |
| coro-prime-sieve | 2026-12-18 18:01 | 🟢 **57.8** | 🔴 89.1 |

<!-- /results -->
