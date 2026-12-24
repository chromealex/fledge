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

Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.6; median of 5 runs.

## Run time, seconds

<!-- chart: threads-run-time unit=" s" title="Run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 13.8" -->
| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam | go |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 0.127 | 🔴 2.52 | 0.187 | 0.127 | 🔴 2.52 | 🟢 **0.122** | – | – | – |
| pmap | 🟢 **0.0311** | 0.0766 | 🟢 **0.0307** | 0.0611 | 🔴 0.0791 | 0.0358 | – | – | – |
| pipe | 🟢 **0.193** | 🟢 **0.193** | 0.207 | – | – | – | 🔴 1.62 | 0.32 | – |
| ptree | 🟢 **0.0393** | 0.158 | 0.0464 | 0.296 | 🔴 0.56 | 0.297 | – | – | – |

## Peak memory, MB

<!-- chart: threads-memory unit=" MB" title="Peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 13.8" -->
| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam | go |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 2.1 | 🟢 **1.2** | 2.2 | 🔴 3.0 | 1.4 | 2.5 | – | – | – |
| pmap | 383.6 | 382.7 | 383.7 | 384.5 | 382.9 | 384.0 | – | – | – |
| pipe | 1.7 | 🔴 1.8 | 🔴 1.8 | – | – | – | 🟢 **1.6** | 1.7 | – |
| ptree | 🔴 89.0 | 73.3 | 🔴 90.3 | 20.9 | 🟢 **18.2** | 23.0 | – | – | – |

## Size of the source: tokens (o200k_base)

<!-- chart: threads-tokens unit="" title="Size of the source: tokens (o200k_base)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-22, load 11.2" -->
| | fledge --release | rust rayon | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|---:|
| psum | 🟢 **139** | 146 | 🔴 309 | – | – |
| pmap | 🟢 **73** | 108 | 🔴 249 | – | – |
| pipe | 🟢 **232** | – | – | 🔴 320 | 274 |
| ptree | 🟢 **188** | 218 | 🔴 349 | – | – |

[Rattle](https://github.com/anthropics/rattle) takes ordinary Rust files, so its tokens and lines for the two std columns would equal Rust's; not compiled with Rattle yet (`bench/rattle`).
