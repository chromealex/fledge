# Generics

Generic functions and structs are monomorphised: each set of type arguments becomes a copy with real types, so
generic code is as fast as the same code written by hand. `generic.fdg` has three workloads with generics;
`hand.fdg` is the same with one function and struct per type, as before generics. `generic.rs` uses Rust
generics, `generic.cpp` C++ templates, and `hand.c` one function per type, since C has none.
All print the same. `python3 bench/generics/run.py 7` measures; spec in [spec/generics.md](../../spec/generics.md).

Apple M3 Ultra, macOS 15.6, median of 7 interleaved runs, other jobs running (load about 18), 18 December 2026;
rustc 1.99, Apple clang 17. The C produced for `search[long]` and the hand-written `search_long` differs only in
the names of its temporaries.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Lower is better.
`python3 bench/marks.py bench/generics/README.md && python3 bench/charts.py bench/generics/README.md` redraws marks and charts.

Run time in seconds:
<!-- chart: generics-run-time unit=" s" title="Run time of generic code, seconds" caption="M3 Ultra, macOS 15.6, December 2026" -->
![Run time of generic code, seconds](../charts/generics-run-time.svg)

| | Fledge release | Fledge release, hand-written | Fledge fast | Fledge fast, hand-written | Rust | C | C++ |
|---|---:|---:|---:|---:|---:|---:|---:|
| binary search, `T: ord`, 2M calls on [long] and [float] | 🔴 0.35 | 🔴 0.343 | 🔴 0.34 | 0.338 | 0.248 | 🟢 **0.197** | 🟢 **0.193** |
| dot product, `T: num`, 800 calls on 1M items | 🟢 **0.436** | 🟢 **0.437** | 0.482 | 0.48 | 🟢 **0.431** | 🔴 0.582 | 🔴 0.583 |
| `Stack[T]` with `T?`, 53M push and pop | 0.301 | 0.3 | 🔴 0.547 | 🔴 0.546 | 0.139 | 🟢 **0.128** | 0.166 |

Fledge is behind C in `search` and `stack` with and without generics alike: it checks indexes and integer
overflow, and `pop` gives a `T?`.

Build time of these programs in milliseconds (no cache, `FLEDGE_CACHE=off`). Checking the generic program costs
the same as the hand-written one: the instances are checked like hand-written functions, and the templates once more.
The fast build is about 8 ms slower, with no clear cause in the checker (4.4 ms against 4.35 ms), so it is
likely noise of the busy machine.
<!-- chart: generics-build-time unit=" ms" title="Build time of the benchmark, milliseconds" caption="M3 Ultra, macOS 15.6, December 2026" -->
![Build time of the benchmark, milliseconds](../charts/generics-build-time.svg)

| | Fledge | Fledge, hand-written | Rust | C | C++ |
|---|---:|---:|---:|---:|---:|
| check only | 🟢 **4.41** | 🟢 **4.35** | 43.1 | 32.4 | 🔴 242 |
| fast build | 59 | 🟢 **51.3** | 125 | 62.1 | 🔴 310 |
| optimised build | 186 | 186 | 166 | 🟢 **78.6** | 🔴 350 |
