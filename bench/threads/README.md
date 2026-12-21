# Benchmarks of threads

Programs for spec/concurrency.md, in Fledge and Rust. `python3 bench/threads/bench.py [runs]` builds and runs
them, checks that all print the same, and prints the tables below (`--rust-only` before Fledge has `parallel`
and `spawn`). Go versions go in go/ and run when `go` is installed (it is not on the test machine).

- psum: sum of Collatz steps of 1..20M. A parallel loop with a sum; items differ much in cost.
- pmap: 100M slots of floor(sqrt(i)), then their sum. Bound by memory.
- pipe: a producer, 4 workers and a collector over channels of 1024 values, 2M messages.
- ptree: 10 binary trees of depth 20, built and counted with `parallel { }` (rayon::join; in std::thread the
  top 4 levels get threads).

`fledge` is `fledge run` (Cranelift JIT), `fledge --release` the C build; "1 thread" is FLEDGE_THREADS=1 and
RAYON_NUM_THREADS=1. Measured while other agents worked on the machine, so differences under ~10%
are noise. Go is not installed on the test machine.

- psum: within ~15% of rayon and std::thread; the parts of the loop are spread over the range, 32 a thread.
- pmap: as fast as std::thread and faster than rayon: the parts of the fill start each where the last one of
  the same thread ended, and a long `sum` of ints is added up on the threads too.
- pipe: faster than crossbeam and mpsc: the ring of a channel hands over runs of values under one lock.
- ptree: Fledge forks only in the top log2(threads)+3 levels and runs the rest as plain code, so it is ~7x
  faster than rayon::join at every level; its trees live in loan arenas (bump memory), which costs ~5x the
  peak memory of Rust's Box trees that are freed one by one.

Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.1; median of 5 runs.

## Run time, seconds

<!-- chart: threads-run-time unit=" s" title="Run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.1" -->
| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam | go |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 0.165 | 🔴 2.76 | 0.25 | 🟢 **0.141** | 🔴 2.77 | 🟢 **0.143** | – | – | – |
| pmap | 0.0413 | 🔴 0.0843 | 0.0415 | 0.0508 | 🔴 0.086 | 🟢 **0.0394** | – | – | – |
| pipe | 🟢 **0.217** | 0.224 | 0.251 | – | – | – | 🔴 1.84 | 0.396 | – |
| ptree | 🟢 **0.0429** | 0.214 | 0.0493 | 0.304 | 🔴 0.579 | 0.301 | – | – | – |

## Peak memory, MB

<!-- chart: threads-memory unit=" MB" title="Peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.1" -->
| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam | go |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 1.9 | 🟢 **1.2** | 1.9 | 🔴 3.0 | 1.5 | 2.5 | – | – | – |
| pmap | 383.5 | 382.7 | 383.5 | 384.5 | 383.0 | 384.1 | – | – | – |
| pipe | 🔴 1.8 | 🔴 1.8 | 🔴 1.8 | – | – | – | 🟢 **1.7** | 🟢 **1.7** | – |
| ptree | 🔴 143.9 | 73.3 | 🔴 146.6 | 🟢 **24.6** | 25.5 | 27.3 | – | – | – |

## Size of the source: tokens (o200k_base)

<!-- chart: threads-tokens unit="" title="Size of the source: tokens (o200k_base)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.1" -->
| | fledge --release | rust rayon | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|---:|
| psum | 🟢 **139** | 146 | 🔴 309 | – | – |
| pmap | 🟢 **73** | 108 | 🔴 249 | – | – |
| pipe | 🟢 **232** | – | – | 🔴 320 | 274 |
| ptree | 🟢 **188** | 218 | 🔴 349 | – | – |

[Rattle](https://github.com/anthropics/rattle) takes ordinary Rust files, so its tokens and lines for the two std columns would equal Rust's; not compiled with Rattle yet (`bench/rattle`).
