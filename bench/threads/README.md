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
RAYON_NUM_THREADS=1. Measured under the load of other agents (14 to 17 on 28 cores), so differences under ~10%
are noise. Go is not installed on the test machine.

- psum: as fast as rayon and std::thread.
- pmap: ~2x slower than Rust, and barely faster than on 1 thread: the time goes to what runs in one thread
  (filling the 400 MB array and the plain `sum`), while Rust sums in parallel too. Open.
- pipe: between std mpsc and crossbeam; crossbeam's lock-free queues are ~2.7x faster than Fledge's ring
  with one mutex.
- ptree: Fledge forks only in the top log2(threads)+3 levels and runs the rest as plain code, so it is ~7x
  faster than rayon::join at every level; its trees live in loan arenas (bump memory), which costs ~5x the
  peak memory of Rust's Box trees that are freed one by one.

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.0; median of 5 runs.

## Run time, seconds

<!-- chart: threads-run-time unit=" s" title="Run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.0" -->
![Run time, seconds](../charts/threads-run-time.svg)

| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 0.182 | 🔴 2.89 | 0.279 | 0.175 | 🔴 2.9 | 🟢 **0.166** | – | – |
| pmap | 0.0977 | 🔴 0.103 | 0.0964 | 0.0546 | 0.0919 | 🟢 **0.0414** | – | – |
| pipe | 1.44 | 1.39 | 1.43 | – | – | – | 🔴 1.87 | 🟢 **0.521** |
| ptree | 🟢 **0.0462** | 0.208 | 0.0581 | 0.318 | 🔴 0.591 | 0.302 | – | – |

## Peak memory, MB

<!-- chart: threads-memory unit=" MB" title="Peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.0" -->
![Peak memory, MB](../charts/threads-memory.svg)

| | fledge --release | fledge --release, 1 thread | fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 1.9 | 🟢 **1.2** | 2.0 | 🔴 3.1 | 1.5 | 2.4 | – | – |
| pmap | 383.5 | 382.7 | 383.4 | 384.5 | 383.0 | 384.0 | – | – |
| pipe | 🔴 1.8 | 🟢 **1.7** | 🟢 **1.7** | – | – | – | 🔴 1.8 | 🔴 1.8 |
| ptree | 145.6 | 73.3 | 🔴 153.7 | 29.2 | 28.8 | 🟢 **27.1** | – | – |

## Size of the source: tokens

<!-- chart: threads-tokens unit="" title="Size of the source: tokens" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.0" -->
![Size of the source: tokens](../charts/threads-tokens.svg)

| | fledge --release | rust rayon | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|---:|
| psum | 🟢 **126** | 153 | 🔴 323 | – | – |
| pmap | 🟢 **76** | 131 | 🔴 298 | – | – |
| pipe | 🟢 **220** | – | – | 🔴 337 | 275 |
| ptree | 🟢 **190** | 247 | 🔴 378 | – | – |
