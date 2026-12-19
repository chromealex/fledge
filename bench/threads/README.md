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
RAYON_NUM_THREADS=1. Measured under the load of other agents (23 to 35 on 28 cores), so differences under ~10%
are noise. Go is not installed on the test machine.

- psum: as fast as rayon and std::thread.
- pmap: ~2x slower than Rust, and barely faster than on 1 thread: the time goes to what runs in one thread
  (filling the 400 MB array and the plain `sum`), while Rust sums in parallel too. Open.
- pipe: between std mpsc and crossbeam; crossbeam's lock-free queues are ~2.7x faster than Fledge's ring
  with one mutex.
- ptree: Fledge forks only in the top log2(threads)+3 levels and runs the rest as plain code, so it is ~7x
  faster than rayon::join at every level; its trees live in loan arenas (bump memory), which costs ~5x the
  peak memory of Rust's Box trees that are freed one by one.

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23-35 while measured (other agents; these are multi-thread runs on 28 cores, so they are hit hardest), best of 5 interleaved runs (`bench.py 5 --min`), after all merges.

## Run time, seconds

<!-- chart: threads-run-time unit=" s" title="Run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 34.7" -->
![Run time, seconds](../charts/threads-run-time.svg)

| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam | go |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 0.187 | 🔴 2.88 | 0.275 | 🟢 **0.173** | 🔴 2.81 | 0.18 | – | – | – |
| pmap | 0.0761 | 🔴 0.121 | 0.076 | 0.0475 | 0.103 | 🟢 **0.0416** | – | – | – |
| pipe | 🔴 1.4 | 🔴 1.37 | 🔴 1.38 | – | – | – | 0.848 | 🟢 **0.537** | – |
| ptree | 🟢 **0.0507** | 0.212 | 0.0675 | 0.356 | 🔴 0.623 | 0.307 | – | – | – |

## Peak memory, MB

<!-- chart: threads-memory unit=" MB" title="Peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 34.7" -->
![Peak memory, MB](../charts/threads-memory.svg)

| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam | go |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 1.9 | 🟢 **1.2** | 1.9 | 🔴 3.0 | 1.5 | 2.3 | – | – | – |
| pmap | 383.3 | 382.7 | 383.3 | 384.5 | 382.9 | 383.9 | – | – | – |
| pipe | 🟢 **1.6** | 1.7 | 1.7 | – | – | – | 🟢 **1.6** | 🔴 1.8 | – |
| ptree | 🔴 139.2 | 73.3 | 131.3 | 33.3 | 29.2 | 🟢 **28.3** | – | – | – |

## Size of the source: tokens (o200k_base)

Without comments and blank lines, counted by `python3 bench/threads/bench.py --tokens`.

<!-- chart: threads-tokens unit="" title="Size of the source: tokens (o200k_base)" caption="tokenizer o200k_base" -->
![Size of the source: tokens (o200k_base)](../charts/threads-tokens.svg)

| | fledge --release | rust rayon | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|---:|
| psum | 🟢 **139** | 146 | 🔴 309 | – | – |
| pmap | 🟢 **73** | 108 | 🔴 249 | – | – |
| pipe | 🟢 **232** | – | – | 🔴 320 | 274 |
| ptree | 🟢 **188** | 218 | 🔴 349 | – | – |

[Rattle](https://github.com/anthropics/rattle) takes ordinary Rust files, so its tokens and lines for the two std columns would equal Rust's; not compiled with Rattle yet (`bench/rattle`).
