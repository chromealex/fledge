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

- nsieve uses a `[bool]` array. Primes below 16384 mark multiples one block at a time.
  As in `1.c`, every prime starts at twice its value and marks every multiple below the limit.
  The upper half needs only a count. Earlier results used a flat sieve in prime order.
- merkletrees: one struct `Node` with optional children and an optional hash.
  **Local comparison only.** Fledge can reclaim nodes together in a region. The
  [upstream rules](programs/merkletrees/1.java#L1-L13) require individual frees or garbage collection.
  The December 18 measurements remain in the tables for reference. They cannot establish a Hanabi win.
- lru: the library's LRU cache (`collections.lru`), as the Go and Python programs use their libraries' ordered maps;
  the generator is the suite's 32-bit LCG.
- coro-prime-sieve: `spawn` and `channel(1)` as `1.go`. Fledge tasks are OS threads, not coroutines, so 1000
  filters are 1000 threads; the compiled table uses the suite's smaller size, 1000, for every language.

Sizes: the larger of the suite's two test inputs for the compiled table, the smaller for interpreters; the unit test
inputs in `tests/public.sh`.

## Results

The [December 21 nsieve run](nsieve-all-21dec.jsonl) used Fledge `16dec562` with the blocked sieve above.
All 19 programs ran four times in alternating order under load. To repeat the run, use
`python3 bench/public/hanabi/bench.py measure --interleave 4 nsieve`.
The [pinned C++ list](https://github.com/hanabi1224/Programming-Language-Benchmarks/blob/ad18b203dd1769724f4eea94fc3ac1e99f6593e0/bench/bench_cpp.yaml#L18-L20)
includes only `1.cpp`. In a [separate four-round comparison](nsieve-extra-21dec.jsonl) at input 12,
the additional [2.cpp](programs/nsieve/2.cpp) took 46.77 ms at best and Fledge release took 138.96 ms.
That implementation stores only odd numbers and stops marking after the square root.

The December 20 LRU run used CLOCK_UPTIME_RAW and native ARM64 programs.
The slower C# program took over three seconds per run. It ran three times. All other LRU programs ran five times.
The tables omit older Ruby runs made under Rosetta. The raw file keeps them.

<!-- results -->

**Measured under load.** Other jobs ran on this machine. See the last table for load averages. Repeat on an idle machine. Runs on December 18 may be off by 50 to 120 ms. See [the clock of macOS](../../README.md#the-clock-of-macos).

### compiled: run time, seconds

<!-- chart: public-hanabi-compiled-time unit=" s" title="hanabi1224 Programming-Language-Benchmarks, compiled: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-21, load 13-89, best of 1–5, measured under load" -->
![hanabi1224 Programming-Language-Benchmarks, compiled: run time, seconds](../../charts/public-hanabi-compiled-time.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nsieve 12 | 🟢 **0.143** | 0.199 | 0.238 | 🔴 0.34 | 0.248 | 0.247 | 0.316 | 0.274 |
| merkletrees 17 | 🟢 **0.12** | 0.229 | – | – | 🔴 1.33 | 0.54 | 0.287 | 0.449 |
| lru 1000 3000000 | 🟢 **0.116** | 0.146 | – | – | 0.122 | 0.31 | – | 🔴 0.365 |
| coro-prime-sieve 1000 | 31.9 | 🔴 34.8 | – | – | 0.0566 | 🟢 **0.0503** | 0.962 | 2.22 |

### compiled: peak memory, MB

<!-- chart: public-hanabi-compiled-memory unit=" MB" title="hanabi1224 Programming-Language-Benchmarks, compiled: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-21, load 13-89, best of 1–5, measured under load" -->
![hanabi1224 Programming-Language-Benchmarks, compiled: peak memory, MB](../../charts/public-hanabi-compiled-memory.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nsieve 12 | 40.390625 | 40.40625 | 69.515625 | 🟢 **6.125** | 69.6875 | 73.34375 | 104.015625 | 🔴 109.96875 |
| merkletrees 17 | 50.2 | 50.2 | – | – | 🟢 **32** | 38 | 🔴 507.2 | 339.3 |
| lru 1000 3000000 | 🟢 **1.4** | 🟢 **1.4** | – | – | 1.5 | 4.1 | – | 🔴 44.9 |
| coro-prime-sieve 1000 | 39.8 | 39.9 | – | – | 🟢 **3.3** | 7.6 | 🔴 95.5 | 86.7 |

### interpreters: run time, seconds

<!-- chart: public-hanabi-interp-time unit=" s" title="hanabi1224 Programming-Language-Benchmarks, interpreters: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-21, load 13-89, best of 1–5, measured under load" -->
![hanabi1224 Programming-Language-Benchmarks, interpreters: run time, seconds](../../charts/public-hanabi-interp-time.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | PHP |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nsieve 10 | 0.249 | 🟢 **0.0471** | – | – | 0.963 | 0.346 | 🔴 1.95 | – | – |
| merkletrees 15 | 0.73 | 🟢 **0.0607** | 0.117 | 0.0689 | 🔴 6.32 | 0.236 | – | 1.71 | 0.333 |
| lru 100 500000 | 0.282 | 🟢 **0.0409** | 0.232 | 0.192 | 🔴 0.431 | 0.0848 | 0.156 | – | – |
| coro-prime-sieve 1000 | 🔴 35.9 | 30.6 | 0.202 | 🟢 **0.0737** | 0.541 | – | – | – | – |

### interpreters: peak memory, MB

<!-- chart: public-hanabi-interp-memory unit=" MB" title="hanabi1224 Programming-Language-Benchmarks, interpreters: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-21, load 13-89, best of 1–5, measured under load" -->
![hanabi1224 Programming-Language-Benchmarks, interpreters: peak memory, MB](../../charts/public-hanabi-interp-memory.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | PHP |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nsieve 10 | 🟢 **16.421875** | 18.625 | – | – | 🔴 340.953125 | 129.859375 | 153.671875 | – | – |
| merkletrees 15 | 🔴 397.5 | 🟢 **18.9** | 78.3 | 62.1 | 53.5 | 105.1 | – | 50.8 | 42.4 |
| lru 100 500000 | 🟢 **9.8** | 11.4 | 45.7 | 🔴 58.2 | 🟢 **9.9** | 32.5 | 15.5 | – | – |
| coro-prime-sieve 1000 | 🔴 147.4 | 117.6 | 51.1 | 🟢 **35.6** | 🟢 **36.5** | – | – | – | – |

### System load during the runs

| task | started | load before | load after |
|---|---|---:|---:|
| nsieve | 2026-12-21 08:02 | 🔴 15.1 | 🟢 **12.7** |
| merkletrees | 2026-12-18 17:55 | 🔴 41.0 | 🟢 **24.2** |
| lru | 2026-12-20 18:44 | 🟢 **48.7** | 🔴 50.7 |
| coro-prime-sieve | 2026-12-18 18:01 | 🟢 **57.8** | 🔴 89.1 |

<!-- /results -->
