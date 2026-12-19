# Generics

Generic functions and structs are monomorphised: each set of type arguments becomes a copy with real types, so
generic code is as fast as the same code written by hand. `generic.fdg` has three workloads with generics;
`hand.fdg` is the same with one function and struct per type, as before generics. `generic.rs` uses Rust
generics, `generic.cpp` C++ templates, and `hand.c` one function per type, since C has none.
All print the same. `python3 bench/generics/run.py 7` measures; spec in [spec/generics.md](../../spec/generics.md).

Apple M3 Ultra, macOS 15.6, median of 7 interleaved runs (run.py has no --min), other jobs running (load about 9-13), 18 December 2026;
rustc 1.99, Apple clang 17. The C produced for `search[long]` and the hand-written `search_long` differs only in
the names of its temporaries.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Lower is better.
`python3 bench/marks.py bench/generics/README.md && python3 bench/charts.py bench/generics/README.md` redraws marks and charts.

Run time in seconds:
<!-- chart: generics-run-time unit=" s" title="Run time of generic code, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 9-13, median of 7" -->
![Run time of generic code, seconds](../charts/generics-run-time.svg)

| | Fledge release | Fledge release, hand-written | Fledge fast | Fledge fast, hand-written | Rust | C | C++ |
|---|---:|---:|---:|---:|---:|---:|---:|
| binary search, `T: ord`, 2M calls on [long] and [f64] | 0.209 | 0.212 | 🔴 0.265 | 🔴 0.264 | 0.16 | 🟢 **0.128** | 🟢 **0.127** |
| dot product, `T: num`, 800 calls on 1M items | 🟢 **0.419** | 🟢 **0.42** | 0.464 | 0.463 | 🟢 **0.417** | 🔴 0.563 | 🔴 0.563 |
| `Stack[T]` with `T?`, 53M push and pop | 0.208 | 0.207 | 🔴 0.317 | 🔴 0.308 | 0.126 | 🟢 **0.115** | 0.152 |

Fledge is behind C in `search` and `stack` with and without generics alike: it checks indexes and integer
overflow, and `pop` gives a `T?`.

Build time of these programs in milliseconds (no cache, `FLEDGE_CACHE=off`). Checking the generic program costs
the same as the hand-written one: the instances are checked like hand-written functions, and the templates once more.
Fast and optimised builds of the two take the same time.
<!-- chart: generics-build-time unit=" ms" title="Build time of the benchmark, milliseconds" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 9-13, median of 7" -->
![Build time of the benchmark, milliseconds](../charts/generics-build-time.svg)

| | Fledge | Fledge, hand-written | Rust | C | C++ |
|---|---:|---:|---:|---:|---:|
| check only | 4.72 | 🟢 **3.92** | 41.1 | 31.7 | 🔴 205 |
| fast build | 🟢 **48** | 🟢 **47.1** | 111 | 56.2 | 🔴 247 |
| optimised build | 178 | 178 | 152 | 🟢 **69** | 🔴 276 |
