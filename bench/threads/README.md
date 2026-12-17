# Benchmarks of threads

Programs for spec/concurrency.md, in Fledge and Rust. `python3 bench/threads/bench.py [runs]` builds and runs
them, checks that all print the same, and prints the tables below (`--rust-only` before Fledge has `parallel`
and `spawn`). Go versions go in go/ and run when `go` is installed (it is not on the test machine).

- psum: sum of Collatz steps of 1..20M. A parallel loop with a sum; items differ much in cost.
- pmap: 100M slots of floor(sqrt(i)), then their sum. Bound by memory.
- pipe: a producer, 4 workers and a collector over channels of 1024 values, 2M messages.
- ptree: 10 binary trees of depth 20, built and counted with `parallel { }` (rayon::join; in std::thread the
  top 4 levels get threads).

**Fledge columns follow when the compiler has `parallel` and `spawn` (phase 2).** Rust only so far, under the
load of other agents.

## Rust

<!-- chart: threads-run-time unit=" s" title="Run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 15.5, median of 3" -->
![Run time, seconds](../charts/threads-run-time.svg)

| | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|---:|
| psum | 0.168 | 🔴 2.88 | 🟢 **0.155** | – | – |
| pmap | 0.0489 | 🔴 0.0887 | 🟢 **0.0403** | – | – |
| pipe | – | – | – | 🔴 1.94 | 🟢 **0.527** |
| ptree | 0.333 | 🔴 0.602 | 🟢 **0.305** | – | – |

<!-- chart: threads-tokens unit="" title="Size of the source: tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![Size of the source: tokens](../charts/threads-tokens.svg)

| | rust rayon | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|
| psum | 🟢 **153** | 🔴 323 | – | – |
| pmap | 🟢 **131** | 🔴 298 | – | – |
| pipe | – | – | 🔴 337 | 🟢 **275** |
| ptree | 🟢 **247** | 🔴 378 | – | – |
