# kostya/benchmarks

[kostya/benchmarks](https://github.com/kostya/benchmarks): programs "as the average developer would write them".
Taken here: brainfuck (a tree-walking interpreter of Brainfuck, running the suite's `bench.b` and `mandel.b`) and
primes (sieve of Atkin to 5,000,000, a trie of the primes' digits, the primes starting with 32338). Its matmul is
covered by plb2; base64 and json measure libraries, which bench/modules already compares (encoding, json).

## Source

- https://github.com/kostya/benchmarks, commit `83852b246c4f6342ba676d3f2eabc21c3089ef18` (2026-11-26), cloned to
  `upstream/` (not in git). The programs used are copied unchanged to `programs/`, with the suite's notify helpers
  (`common/libnotify`, `common/rust`, `common/go`): each program tells a listener on localhost:9001 when it starts and
  stops. The harness accepts these connections and reads the messages.
- Licence: MIT, Copyright (c) 2014 Konstantin Makarchev (`LICENSE` here).

## Columns and builds

The suite's `common/commands.mk`: C `clang -O3 -march=native -flto -std=c23` (here `-mcpu=native`, `-std=c2x`; the
x86-only `-Wa,-mbranches-within-32B-boundaries` dropped), C++ the same with `-std=c++23 -stdlib=libc++`, Rust `cargo
build --release` with `-C target-cpu=native`, Go `go build`, Java `javac`/`java` (OpenJDK 27), C# `dotnet build -c
Release` (.NET 10; the suite asks for .NET 11), Swift `swiftc -parse-as-library -O`. Interpreters: Node.js, Bun,
Python 3 (`bf3.py`), PyPy, PHP with the tracing JIT, Ruby with YJIT. Not used: the suite's Lua versions (they load the
notify library as a C module built for Lua 5.5 headers that Homebrew's Lua lacks), Kotlin, Zig, Crystal, D, Nim and
the other languages not installed here. primes has no C, C# or Swift version in the suite.

Fledge: `fdg/bf.fdg` and `fdg/primes.fdg`, the same steps as `bf.c` and `primes.cpp`/`primes.py`: an enum of ops with
nested loops for Brainfuck, a growing tape; for primes a `[bool]` sieve, a trie of structs with `{int: Node}`
children and a queue as an array with a read index. bf prints line by line (the C version prints byte by byte,
unbuffered). Outputs are compared before timing; primes is compared without commas (Go prints `[a b c]`).

## Results

The [December 21 interleaved series](bf-bench-interleaved-21dec.jsonl) used the same nine binaries as
the first December 21 series. The harness verified all 17 executable and library files before launch.
Each round ran each remaining program once, reversing the order every other round.
All 43 answers matched. The machine was busy, with load averages between
29.1 and 41.3 during the runs. The tables use this complete series.
The interpreter measurements are unchanged.

The [first 43 compiled bench.b runs](bf-bench-recursive-c690b956.jsonl) cover all nine implementations.
The Fledge release compiler now defers temporary arenas in recursive walks over borrowed data.
Every output matched. External load was high and varied between programs.
The interpreter results are unchanged.

A [separate comparison](bf-bench-pairs-20dec.csv) alternated the baseline and the changed
release build on the same input, reversing the order in each of four pairs. All eight outputs
matched. The baseline was `924662dd`. The candidate added the recursive walk change in
`04a6f441`. Median elapsed time went from 3.265 s to 0.969 s and child CPU time from
3.242 s to 0.954 s. The CSV gives seconds, peak RSS in KiB and system load. These runs
compare two compiler versions and are excluded from the language rankings.

The [previous 41 compiled bench.b runs](bf-bench-20dec.jsonl) used the internal SSD on 20 December.
All nine programs produced the same output. Both Fledge builds took over three seconds per run
and stopped after three attempts. The other seven programs ran five times each.
Fledge release took 3.175 s at best. The earlier 0.911 s result did not repeat.

The [30 compiled primes runs](primes-20dec.jsonl) at 23:04 MSK on 20 December used identical copies
of the executables on the internal SSD. All five runs per program count, including the first.
Fledge release took 207.5 ms on the first run and 50.3 to 54.8 ms on the next four.
Go and Fledge were within 1% at their best. The host was busy.
The [earlier run](https://github.com/chromealex/fledge/blob/ae806a8f/bench/public/kostya/results.json)
gave 141.1 ms for Fledge release with the same binary. The cause of the difference is unknown.

Everything at the suite's sizes; runs over 30 s are measured once, from the next measurement on runs over 3 s three times.
In Python, mandel.b takes 31 minutes, so it is not measured again with the others: its number, 1856 s, is one run of 18 December
2026, 16:51, commit b1cbebe5 (CPython 3.10, load 23). bench/final.sh measures the other languages once on mandel.b.

<!-- results -->

**Measured under load.** Other jobs ran on this machine. See the last table for load averages. Repeat on an idle machine. Runs on December 18 may be off by 50 to 120 ms. See [the clock of macOS](../../README.md#the-clock-of-macos).

### compiled: run time, seconds

<!-- chart: public-kostya-compiled-time unit=" s" title="kostya/benchmarks, compiled: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-21, load 13-57, best of 3–5, measured under load" -->
![kostya/benchmarks, compiled: run time, seconds](../../charts/public-kostya-compiled-time.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| brainfuck bench.b | 1.5 | 🔴 9.26 | 🟢 **1.38** | 1.4 | 🟢 **1.35** | 1.49 | 1.79 | 1.68 | 2.37 |
| brainfuck mandel.b | 9.8 | 17.8 | 🔴 21.4 | 9.87 | 13.9 | 11.8 | 17.7 | 🟢 **8.54** | 19.7 |
| primes 5M, prefix 32338 | 🟢 **0.0503** | 0.071 | – | 0.0569 | 0.118 | 🟢 **0.0507** | 🔴 0.169 | – | – |

### compiled: peak memory, MB

<!-- chart: public-kostya-compiled-memory unit=" MB" title="kostya/benchmarks, compiled: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-21, load 13-57, best of 3–5, measured under load" -->
![kostya/benchmarks, compiled: peak memory, MB](../../charts/public-kostya-compiled-memory.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| brainfuck bench.b | 1.328125 | 1.5625 | 🟢 **1.1875** | 1.34375 | 1.3125 | 4.5625 | 🔴 45.390625 | 42.9375 | 2.578125 |
| brainfuck mandel.b | 1.7 | 1.7 | 🟢 **1.5** | 2 | 1.7 | 5.9 | 🔴 52.5 | 44.3 | 2.6 |
| primes 5M, prefix 32338 | 99.984375 | 100.28125 | – | 🟢 **71.046875** | 76.1875 | 82.796875 | 🔴 168.609375 | – | – |

### interpreters: run time, seconds

**The Ruby column is not right, its times are too slow.** It was measured on 18 December 2026 with an x86-64 Ruby 3.4.2, which this Mac translates with Rosetta; all other languages ran as ARM64 programs. It will be measured again before 1.0.

<!-- chart: public-kostya-interp-time unit=" s" title="kostya/benchmarks, interpreters: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 21-57, best of 1–5, measured under load" -->
![kostya/benchmarks, interpreters: run time, seconds](../../charts/public-kostya-interp-time.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| brainfuck bench.b | 21.5 | 🟢 **1.29** | 2.57 | 2.44 | 🔴 103 | 10.2 | 21.8 |
| brainfuck mandel.b | 226 | 🟢 **16.2** | 28.7 | 31.7 | 🔴 1.86e+03 | 52.5 | 236 |
| primes 5M, prefix 32338 | 0.445 | 🟢 **0.0955** | 0.505 | 0.269 | 🔴 4.89 | 0.756 | 2.2 |

### interpreters: peak memory, MB

**The Ruby column is not right, its times are too slow.** It was measured on 18 December 2026 with an x86-64 Ruby 3.4.2, which this Mac translates with Rosetta; all other languages ran as ARM64 programs. It will be measured again before 1.0.

<!-- chart: public-kostya-interp-memory unit=" MB" title="kostya/benchmarks, interpreters: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 21-57, best of 1–5, measured under load" -->
![kostya/benchmarks, interpreters: peak memory, MB](../../charts/public-kostya-interp-memory.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| brainfuck bench.b | 🟢 **5.8** | 9.4 | 38.9 | 36.9 | 11.8 | 🔴 91.7 | 19.7 |
| brainfuck mandel.b | 🟢 **6.3** | 8.4 | 46.1 | 37.5 | 14.1 | 🔴 94 | 22 |
| primes 5M, prefix 32338 | 🟢 **136.1** | 🟢 **132.1** | 192.6 | 🟢 **136** | 247.2 | 🔴 303.2 | 204.6 |

### System load during the runs

| task | started | load before | load after |
|---|---|---:|---:|
| bf-bench compiled | 2026-12-21 00:33 | 🟢 **27.9** | 🔴 40.7 |
| bf-bench interp | 2026-12-18 16:32 | 21.2 | 20.9 |
| bf-mandel compiled | 2026-12-18 16:51 | 🟢 **22.5** | 🔴 57.4 |
| bf-mandel interp | 2026-12-18 16:51 | 🟢 **22.5** | 🔴 57.4 |
| primes compiled | 2026-12-20 23:04 | 13.1 | 12.8 |
| primes interp | 2026-12-18 17:50 | 🟢 **48.7** | 🔴 57.4 |

<!-- /results -->
