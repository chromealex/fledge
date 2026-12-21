# Benchmarks of shared memory and job graphs

Programs for the EXPERIMENTAL parts of spec/concurrency.md, in Fledge, Rust (rayon, crossbeam) and C++.
`python3 bench/jobs/bench.py [runs] [--min]` builds and runs them, checks that all print the same, and prints the
tables below. Run it with `job --bench`.

- ecs: 200 frames of a job graph of 64 systems over 100k entities. There are 16 components of f64; each system
  changes one and reads two. Fledge uses `graph`/`job`/`run` with an in-place `parallel for` in each system.
  "rust rayon" runs the systems in dependency waves, each with `par_chunks_mut`; "systems in turn" runs them one
  after the other, each in parallel. "c++ threads" is a hand-written task graph on a `std::thread` pool, with
  chunks of 4096 entities and dependency counters. All three print the same checksum.
- move: 400 new 8 MB arrays from a producer to a consumer over a channel of 4. Fledge moves them (SEND_MOVE);
  Rust moves its `Vec`. Each array is touched in only two items, so this measures handing big buffers over
  rather than filling them; Rust's allocator keeps more of them resident (peak memory).
- hist: 50M items hashed into 1024 atomic bins from a parallel loop (`atomics` vs `AtomicI64`). Every thread
  hits the same bins, so contention makes the parallel version slower than one thread in both languages.
- ring: 40M f32 from a producer thread through a ring of 4096 places. Fledge moves blocks of 256 with
  `ring_write`/`ring_read` (no allocation); Rust uses crossbeam's `ArrayQueue` one item at a time, because it has
  no bulk operations. The producer and consumer spin on each other, so there is no 1-thread column.

Notes: the ecs programs keep the shared setup of the frame (components, systems, the formula of an item, the checksum)
in a library that the tokens do not count, the same in both languages: rust/src/lib.rs and ecslib.fdg. The tokens are
those of the program itself: ecs.fdg, rust/src/bin/ecs_*.rs and cpp/ecs.cpp (one file, which counts all of it).
Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.8; 5 runs.

## Run time, seconds

<!-- chart: jobs-run-time unit=" s" title="Run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.8" -->
![Run time, seconds](../charts/jobs-run-time.svg)

| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, systems in turn | rust crossbeam | c++ threads |
|---|---:|---:|---:|---:|---:|---:|---:|
| ecs | 🟢 **0.641** | 🔴 2 | 🟢 **0.66** | 1.2 | 1.92 | – | 1.31 |
| move | 0.00623 | 0.00733 | 🟢 **0.00584** | – | – | 🔴 0.174 | – |
| hist | 🔴 0.575 | 🟢 **0.0395** | 0.479 | 0.511 | – | – | – |
| ring | 0.54 | – | 🔴 0.757 | – | – | 🟢 **0.286** | – |

## Peak memory, MB

<!-- chart: jobs-memory unit=" MB" title="Peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.8" -->
![Peak memory, MB](../charts/jobs-memory.svg)

| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, systems in turn | rust crossbeam | c++ threads |
|---|---:|---:|---:|---:|---:|---:|---:|
| ecs | 🔴 16.1 | 🟢 **14.5** | 🔴 16.2 | 15.6 | 15.2 | – | 🟢 **14.9** |
| move | 🟢 **1.7** | 🟢 **1.7** | 1.8 | – | – | 🔴 116.6 | – |
| hist | 1.9 | 🟢 **1.2** | 1.9 | 🔴 3.0 | – | – | – |
| ring | 1.4 | – | 1.4 | – | – | 1.4 | – |

## Size of the source: tokens

<!-- chart: jobs-tokens unit="" title="Size of the source: tokens" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.8" -->
![Size of the source: tokens](../charts/jobs-tokens.svg)

| | fledge --release | rust rayon | rust rayon, systems in turn | rust crossbeam | c++ threads |
|---|---:|---:|---:|---:|---:|
| ecs | 334 | 454 | 🟢 **276** | – | 🔴 1068 |
| move | 🟢 **136** | – | – | 🔴 164 | – |
| hist | 🟢 **101** | 🔴 165 | – | – | – |
| ring | 183 | – | – | 183 | – |
