# Multithreaded benchmarks

> **Preliminary measurements.** On 20 December 2026 we repeated all five worker counts for Fledge,
> Rust and Go in the seven parallel programs, including both Fledge modes in the scripting table.
> Other columns retain their earlier dates. The machine was running other applications.
> Each table lists the dates and the columns measured again.

The same parallel workloads in Fledge and in other languages, each written with the language's own idiomatic
parallelism, timed at 1, 4, 8, 16 and 28 threads on the 28 cores of this Mac (20 performance + 8 efficiency).
Compiled and scripting languages are in separate tables, with the marks (🟢 best, 🔴 worst, 3% ties) and charts of
bench/marks.py and bench/charts.py; each workload also gets a speedup curve.

`bench.py` builds, checks and times everything (see its docstring); `ref.py` is the definition of every workload
in plain serial Python and prints the expected output at any size.

## Pipe time and CPU

The [channel charts](https://chromealex.github.io/fledge/bench/#channels) use
[paired samples](pipe-cpu.json) from 21 December 2026 with six measured rounds.
We used Fledge `f83f8424a8` and the relative path `bench/parallel/fledge/pipe.fdg` for both builds.
The first session measured 1, 4 and 8 workers. The second measured 16 and 28.
The one-minute load rose from 9.84 at the start to 32.29 at the end.
These numbers are preliminary. Other programs used the machine during the run.
The time and memory tables below use the best of three runs in a separate experiment.

With the toolchains below, run `python3 bench/parallel/pipe_cpu.py --runs 6` from the
repository root. It builds both Fledge modes, Go, Rust (crossbeam-channel), C (pthreads) and C++
(oneTBB) with the recipes in `bench.py`. Each processes
two million messages. The order rotates. Every checksum must agree with the serial reference,
including the warm-up. The report in `target/parallel/pipe-cpu.json` includes all samples.
Round zero is the warm-up. The charts use the median of rounds 1 to 6. Without `--runs N` the script measures seven rounds.

For each Fledge build, `vs_go` reports the difference between medians in milliseconds (Fledge minus Go).
Negative means Fledge used less time. It also counts rounds with lower wall time, lower CPU time
and both in the same round. Equal times do not count as wins. The warm-up never counts.

Wall time includes starting and waiting for the executable. CPU time adds user and system time
across its threads for each run before taking the median. More than one core can run at once.
`THREADS` counts workers. Fledge, C, C++ and Rust can run the producer and collector on separate cores.
Go limits simultaneous Go execution with `GOMAXPROCS`. Compare both times at each worker count.

## Channel latency

The [p99 chart](https://chromealex.github.io/fledge/bench/#channels) uses
[round trips](channel-latency.json) with one sender and one receiver. Run both commands from the repository root.

```
python3 bench/parallel/channel_latency.py build --all
python3 bench/parallel/channel_latency.py measure --all
```

All six programs use the same batch sizes, queue capacities and pauses. The order rotates and reverses.
After one warm-up process per program, the chart takes the median of 12 per-process p99 values.
The JSON in `target/parallel/channel-latency/all/results.json` includes each p50, p95 and p99 in nanoseconds.
The chart shows microseconds per batch.
On POSIX the CPU table adds user and system time per process before taking the median.
It includes startup, sorting and all eight profiles. Round zero is excluded.
The run started at 01:57 MSK on 21 December 2026 with Fledge `f83f8424a8`.
The one-minute load was 13.54 at the start and 12.92 before the last round.
Repeat on an idle host before release.

The [22:44 run](https://github.com/chromealex/fledge/blob/e9280ec823631167fb4d95089122347df672369d/bench/parallel/channel-latency.json) on 20 December used an earlier Fledge build.
The [first run](https://github.com/chromealex/fledge/blob/40a8f626b9c3c48a64fa20ceff22bc347e43ed78/bench/parallel/channel-latency.json)
started with 60 compiler processes. Compare revisions in alternating order on the same host to limit scheduling effects.

For the case with a 2 ms pause, each process measures only
100 batches. The 99th observation in sorted order determines its p99.

### Compare Fledge revisions

Run this separately from the throughput comparison. Build each revision from the repository root
with `target/release/fledge build --release bench/parallel/channel_latency.fdg -o target/latency`.
Run `target/latency` on an idle machine. Omit `--release` for the fast build. Alternate the revisions
over several runs and compare the same rows.

A sender measures the time from the first send until the reply for the whole batch. A worker
checks each value and replies after the last one. The gap before a batch, the first exchange
on each channel and sorting are outside the samples. The last three columns are nearest-rank
percentiles in nanoseconds. A batch of 128 on a channel of 64 needs the receiver to make progress.

## Rules for the programs

- Same algorithm in every language, identical output (checked against `ref.py` at the check size and against each
  other at the measured size; a column whose output differs is left out of the tables and named).
- Command line: `PROGRAM ARG`, where ARG is the size (wcount: the path of the word file). C# is one program:
  `parallel WORKLOAD ARG`.
- Number of threads: the environment variable `THREADS` (1, 4, 8, 16, 28). bench.py also sets each language's own
  knob to the same number: `FLEDGE_THREADS`, `RAYON_NUM_THREADS`, `OMP_NUM_THREADS`, `GOMAXPROCS`,
  `DOTNET_PROCESSOR_COUNT`, `PYTHON_CPU_COUNT`, `-XX:ActiveProcessorCount` (Java, Kotlin), `os.cpus()` of
  Node.js/Bun (cpus.cjs). A program uses at most THREADS threads for the work (a producer and a collector of `pipe`
  and the main thread waiting for workers are not counted).
- Idiomatic parallelism per language (no hand-tuned SIMD, no unsafe tricks the language's users would not write):

| column | parallelism |
|---|---|
| Fledge | `parallel for`, `parallel { }`, `spawn`, channels (spec/concurrency.md) |
| C | OpenMP (Homebrew libomp), pthreads where OpenMP does not fit (pipe) |
| C++ | oneTBB (Homebrew tbb): parallel_for/reduce/sort, task_group, concurrent_bounded_queue |
| Rust | rayon; crossbeam channels (pipe) |
| Go | goroutines, channels, sync.WaitGroup |
| Java | parallel streams, ForkJoin (RecursiveTask), Arrays.parallelSort, virtual threads + BlockingQueue (pipe) |
| Kotlin | kotlinx.coroutines (Dispatchers.Default limited to THREADS, async/await, Channel) |
| C# | Parallel.For/ForEach, Tasks, System.Threading.Channels |
| Swift | structured concurrency (withTaskGroup, async let), AsyncStream for pipe |
| Zig | std.Thread, std.Thread.Pool, WaitGroup, Mutex/Condition queues |
| Node.js / Bun | worker_threads, SharedArrayBuffer + Atomics |
| Python | multiprocessing (CPython 3.15 with the GIL; no free-threaded build is installed) |
| PHP | pcntl_fork + socket pairs (the `parallel` extension is not installed) |
| Lua | n/a (no lanes installed) |

## Workloads

All hashes are `fmix32` (the finaliser of MurmurHash3) on 32-bit unsigned numbers, so that JavaScript needs no
BigInt (PHP still multiplies in 16-bit halves, as its 64-bit integers are signed):

```
fmix32(x): x ^= x >> 16; x = x * 0x85EBCA6B mod 2^32; x ^= x >> 13; x = x * 0xC2B2AE35 mod 2^32; x ^= x >> 16
```

| workload | compiled / scripting size | what | output |
|---|---|---|---|
| psum | 20,000,000 / 1,000,000 | sum of the Collatz steps of 1..n (`x = x/2` or `3x+1` until 1); a parallel loop with a sum, items of very different cost | the sum |
| pmap | 100,000,000 / 10,000,000 | an array of n slots `out[i] = floor(sqrt(i))` filled in parallel, then its sum (may be parallel too); bound by memory | the sum |
| pipe | 2,000,000 / 200,000 | a producer sends 0..n-1 into a channel of 1024; THREADS workers take values and send `mix(x)` into a second channel of 1024; the main thread (collector) sums n results. `mix`: `h = x`, 100 times `h = h * 1664525 + 1013904223 mod 2^32` | the sum |
| ptree | 20 / 16 | 10 times: build a binary tree of depth n (a node has 0 or 2 children) with fork-join, then count its nodes with fork-join | the total count |
| psort | 50,000,000 / 5,000,000 | `a[i] = fmix32(i) >> 1` for i < n (31-bit, stored as 32-bit ints), sorted ascending in parallel | `sum a[0] a[n/4] a[n/2] a[3n/4] a[n-1]` |
| wcount | 50,000,000 / 5,000,000 words | count the words of a file (bytes split on ASCII whitespace) with per-thread maps merged at the end | `words W distinct D`, then the 10 most frequent as `word count` (count down, then word up by bytes) |
| utree | 22 / 16 | an irregular tree: a node with id `i` at depth `k` has `h = fmix32(i)`, does 100 rounds `w = fmix32(w + r)` (r = 0..99) starting from `w = h`, and has `h % 5` children (none at depth n) with ids `(h + c + 1) mod 2^32`, c = 0..; root id 1 at depth 0. Fork a task per child while `k < n - 8`, plain recursion below (same cut in every language) | `nodes N sum S` (S: the sum of the final w) |
| http | – | a server with THREADS worker threads answering `GET /` with `Hello, World!` (text/plain, keep-alive), loaded by wrk | requests per second |

Benchmarks Game tasks with official multi-core programs (bench/public/clbg: the fastest published program per
language that builds and prints the official output here, byte for byte unchanged, 3-Clause BSD; Fledge ports of
bench/public/clbg/fdg; for mandelbrot, spectral-norm and fannkuch-redux the ports with SIMD vectors, `use simd`,
*-simd.fdg: the published Rust mandelbrot #4 and spectral-norm #5 and the C# and Swift mandelbrot compute with vectors
too; the fannkuch-redux programs of the other languages do not, and the other Fledge columns of fannkuch-redux run
the plain port, which is faster without clang): mandelbrot 16000, spectral-norm 5500, binary-trees 21, fannkuch-redux 12, k-nucleotide
(fasta 25,000,000 on stdin), regex-redux (fasta 5,000,000). Scripting sizes: 1000, 1000, 16, 10, fasta 2,500,000 and
500,000. The published programs choose their own number of threads from the core count; the knobs above set it
where the language has one; a program that has no knob is measured at 28 threads only (named in the tables).

Check sizes (`bench.py check`, compared with `ref.py`): psum 1000, pmap 1000, pipe 1000, ptree 4, psort 1000,
wcount 1000 words, utree 12 (deep enough to fork).

## Measuring

`job --bench python3 bench/parallel/bench.py measure WORKLOAD --table compiled` (one workload per call; the
wrapper waits until the machine runs no other job). Every version and thread count is run 3 times, interleaved,
and the best time is kept. Peak memory is the peak resident size of the started process (for Python and PHP, which
fork worker processes, that is the parent only; the workers are similar in size). The load average before and
after is written under each workload: other agents' jobs are held off during a run, but idle sessions remain.

### How far the numbers can be compared

- **1 thread means 1 thread.** Every column was run at `THREADS=1` and its processor time compared with the elapsed
  time. Programs that used more are shown at 28 threads only and named under the workload: Swift's `ptree`, `psort`
  and `utree` (its cooperative pool always has a thread per core) and several published Benchmarks Game programs that
  set their own number (`GOMAXPROCS` of 4 or 8, `Pool(4)`, two threads per core) or have no threads. The last row therefore
  says "the limit was 28", not "it used 28". Java's common pool plus the calling thread make two threads
  at a limit of 1, so it needs an empty pool there; workloads measured before that was found have no Java time at 1
  thread and no Java speedup yet.
- **Sorting is not one algorithm.** `psort` uses what each library offers. Fledge's built-in `sort` is a radix sort for
  numbers, which explains its lead; Rust, C++ and Java have parallel comparison sorts; C, Go, Kotlin, C#, Swift and Zig
  have none, so a parallel merge sort is written by hand there.
- **ptree measures memory as much as threads**: Fledge and Zig take nodes from regions, the JVM, Go and .NET from a
  collected heap, C, C++, Rust and Swift one by one. Scripting workers cannot share objects, so they only pass counts back.
- **pipe** does little work per message, so it measures the channel. More workers make most versions slower.
- **The Benchmarks Game programs differ in algorithm and tuning**: several published ones work on
  blocks that the compiler turns into vector code, the Fledge ports do not.
- **Scripting sizes are small** (the slowest interpreter sets them), so starting workers is a large part of the time at
  28 threads. `Fledge run` includes compiling.
- Cores 21 to 28 are efficiency cores, so no curve can reach 28x.

<!-- results -->

## Compiled languages

### Run time at 28 threads, seconds

<!-- chart: parallel-compiled-time-28 unit=" s" title="compiled: run time at 28 threads, s" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 7-50, best of 3" -->
![compiled: run time at 28 threads, s](../charts/parallel-compiled-time-28.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum 20_000_000 | 🟢 **0.134** | 0.2 | 0.149 | 0.154 | 0.142 | 0.216 | 🔴 0.417 | 0.346 | 0.264 | 0.221 | 0.15 |
| pmap 100_000_000 | 🟢 **0.031** | 0.0328 | 0.0347 | 0.0394 | 0.0474 | 0.0366 | 0.15 | 🔴 0.224 | 0.105 | 0.0389 | 0.0338 |
| pipe 2_000_000 | 🟢 **0.235** | 0.286 | 🔴 18.8 | 6.3 | 0.861 | 0.643 | 0.832 | 1.02 | 1.61 | 0.623 | 12 |
| ptree 20 | 🟢 **0.0392** | 0.044 | 0.742 | 0.558 | 0.299 | 0.181 | 0.163 | 0.344 | 1.66 | 🔴 4.96 | 2.54 |
| psort 50_000_000 | 0.108 | 🟢 **0.104** | 0.599 | 0.171 | 0.168 | 0.311 | 0.467 | 🔴 0.869 | 0.379 | 0.215 | 0.219 |
| wcount 50_000_000 | 🟢 **0.78** | 1.05 | 1.42 | 🔴 5.12 | 2.47 | 3.72 | 2.02 | 2.5 | 1.88 | 1.04 | 1.1 |
| utree 22 | 🟢 **0.162** | 0.231 | 0.193 | 🟢 **0.166** | 0.169 | 0.209 | 0.257 | 🔴 0.377 | 🔴 0.37 | 0.2 | 0.304 |
| mandelbrot 16000 | 0.13 | 0.263 | 🔴 11.1 | 0.222 | 🟢 **0.121** | 1.47 | 0.504 | – | 0.333 | 0.128 | – |
| spectralnorm 5500 | 🟢 **0.0307** | 0.0758 | 0.0767 | 🔴 1.15 | 0.0519 | 0.207 | 0.205 | – | 0.106 | 0.875 | – |
| fannkuchredux 12 | 🟢 **0.725** | 1.06 | 1.46 | 1.68 | 0.816 | 4.19 | 1.23 | – | 0.9 | 🔴 24.2 | – |

### Run time at 1 thread, seconds

<!-- chart: parallel-compiled-time-1 unit=" s" title="compiled: run time at 1 thread, s" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 7-50, best of 3" -->
![compiled: run time at 1 thread, s](../charts/parallel-compiled-time-1.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum 20_000_000 | 🟢 **2.77** | 🔴 4.31 | 🟢 **2.8** | 🟢 **2.8** | 🟢 **2.84** | 4.03 | – | 🔴 4.35 | 🔴 4.36 | 4.21 | 🟢 **2.8** |
| pmap 100_000_000 | 0.0777 | 0.0924 | 🟢 **0.073** | 🟢 **0.073** | 0.0875 | 0.122 | – | 0.226 | 🔴 0.446 | 0.145 | 0.117 |
| pipe 2_000_000 | 🟢 **0.155** | 0.168 | 0.562 | 0.474 | 0.481 | 0.26 | – | 0.249 | 🔴 0.897 | 0.646 | 0.466 |
| ptree 20 | 🟢 **0.158** | 0.296 | 1.03 | 0.912 | 0.565 | 0.585 | – | 0.597 | 🔴 1.3 | – | 🟢 **0.155** |
| psort 50_000_000 | 🟢 **0.249** | 0.28 | 2.38 | 2.94 | 1.23 | 3.89 | – | 3.33 | 🔴 4.42 | – | 1.47 |
| wcount 50_000_000 | 🟢 **2.23** | 3.52 | 2.55 | 🔴 7.58 | 4.56 | 6.05 | – | 6.49 | 4.32 | 3.85 | 2.84 |
| utree 22 | 🟢 **3.25** | 4.74 | 3.37 | 🟢 **3.35** | 3.39 | 3.83 | – | 4 | 🔴 5.72 | – | 🟢 **3.33** |
| mandelbrot 16000 | 🟢 **2.33** | 🔴 4.36 | – | 4.15 | 🟢 **2.31** | – | – | – | – | – | – |
| spectralnorm 5500 | 🟢 **0.358** | 🔴 1.17 | 0.965 | – | 0.42 | – | 0.912 | – | 0.89 | – | – |
| fannkuchredux 12 | 🟢 **13.8** | 🔴 19.8 | 17 | 17.8 | 15.9 | – | 19.1 | – | 17.9 | – | – |

### Speedup, 28 threads over 1 thread (higher is better)

<!-- chart: parallel-compiled-speedup unit="x" title="compiled: speedup 28 over 1 thread" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 7-50, best of 3" higher -->
![compiled: speedup 28 over 1 thread](../charts/parallel-compiled-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum 20_000_000 | 20.7 | 🟢 **21.5** | 18.8 | 18.2 | 20.0 | 18.7 | – | 🔴 12.6 | 16.6 | 19.1 | 18.6 |
| pmap 100_000_000 | 2.5 | 2.8 | 2.1 | 1.9 | 1.8 | 3.3 | – | 🔴 1.0 | 🟢 **4.2** | 3.7 | 3.5 |
| pipe 2_000_000 | 0.7 | 0.6 | 🔴 0.0 | 0.1 | 0.6 | 0.4 | – | 0.2 | 0.6 | 🟢 **1.0** | 🔴 0.0 |
| ptree 20 | 4.0 | 🟢 **6.7** | 1.4 | 1.6 | 1.9 | 3.2 | – | 1.7 | 0.8 | – | 🔴 0.1 |
| psort 50_000_000 | 🔴 2.3 | 2.7 | 4.0 | 🟢 **17.2** | 7.3 | 12.5 | – | 3.8 | 11.7 | – | 6.7 |
| wcount 50_000_000 | 2.9 | 3.3 | 1.8 | 🔴 1.5 | 1.8 | 1.6 | – | 2.6 | 2.3 | 🟢 **3.7** | 2.6 |
| utree 22 | 🟢 **20.1** | 🟢 **20.6** | 17.5 | 🟢 **20.2** | 🟢 **20.1** | 18.3 | – | 🔴 10.6 | 15.5 | – | 🔴 10.9 |
| mandelbrot 16000 | 18.0 | 🔴 16.6 | – | 🟢 **18.7** | 🟢 **19.1** | – | – | – | – | – | – |
| spectralnorm 5500 | 11.7 | 🟢 **15.5** | 12.6 | – | 8.1 | – | 🔴 4.4 | – | 8.4 | – | – |
| fannkuchredux 12 | 19.0 | 18.7 | 11.6 | 🔴 10.6 | 🟢 **19.5** | – | 15.6 | – | 🟢 **19.9** | – | – |

### Peak memory at 28 threads, MB

<!-- chart: parallel-compiled-memory unit=" MB" title="compiled: peak memory at 28 threads, MB" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 7-50, best of 3" -->
![compiled: peak memory at 28 threads, MB](../charts/parallel-compiled-memory.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 2.2 | 🟢 **2.1** | 2.9 | 4.1 | 3.0 | 6.3 | 42.0 | 🔴 55.5 | 37.8 | 4.9 | 4.2 |
| pmap | 🟢 **383.6** | 🟢 **383.6** | 🟢 **383.9** | 🟢 **385.8** | 🟢 **384.4** | 🟢 **388.5** | 🔴 434.8 | 🔴 440.1 | 419.9 | 🟢 **385.8** | 🟢 **387.5** |
| pipe | 2.9 | 2.8 | 🟢 **1.8** | 3.7 | 2.6 | 6.4 | 108.3 | 🔴 143.1 | 48.9 | 4.6 | 9.0 |
| ptree | 87.9 | 87.9 | 40.0 | 44.9 | 🟢 **20.7** | 80.4 | 263.9 | 399.9 | 🔴 707.0 | 89.9 | 59.8 |
| psort | 🟢 **194.4** | 🟢 **194.4** | 385.9 | 🟢 **195.0** | 🟢 **194.0** | 390.1 | 🔴 459.3 | 🔴 461.2 | 432.2 | 401.0 | 387.9 |
| wcount | 🟢 **1655.9** | 🟢 **1655.9** | 🔴 2868.0 | 1871.5 | 🟢 **1692.0** | 1707.9 | 2334.6 | 🔴 2871.6 | 1805.4 | 🔴 2870.1 | 🟢 **1686.1** |
| utree | 5.1 | 5.4 | 4.9 | 6.5 | 🟢 **3.1** | 22.9 | 244.0 | 🔴 597.6 | 45.5 | 81.8 | 8.2 |
| mandelbrot | 35.4 | 35.4 | 🟢 **1.1** | 33.2 | 33.8 | 35.6 | 🔴 75.3 | – | 🔴 74.1 | 33.7 | – |
| spectralnorm | 4.8 | 4.9 | 2.6 | 🟢 **1.8** | 3.3 | 5.3 | 🔴 47.4 | – | 37.9 | 3.2 | – |
| fannkuchredux | 2.9 | 2.9 | 2.5 | 3.1 | 2.7 | 4.3 | 🔴 43.8 | – | 38.2 | 🟢 **1.5** | – |

### Size of the source, tokens

<!-- chart: parallel-compiled-tokens unit="" title="compiled: tokens of the source" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 7-50, best of 3" -->
![compiled: tokens of the source](../charts/parallel-compiled-tokens.svg)

| | Fledge release | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 🟢 **103** | 165 | 249 | 153 | 278 | 120 | 207 | 136 | 237 | 🔴 453 |
| pmap | 🟢 **69** | 178 | 307 | 138 | 330 | 94 | 215 | 126 | 217 | 🔴 402 |
| pipe | 🟢 **222** | 753 | 362 | 307 | 260 | 359 | 🟢 **223** | 274 | 🔴 874 | 523 |
| ptree | 🟢 **176** | 426 | 438 | 251 | 407 | 399 | 320 | 392 | 329 | 🔴 690 |
| psort | 🟢 **196** | 621 | 404 | 238 | 637 | 206 | 539 | 703 | 766 | 🔴 904 |
| wcount | 🟢 **447** | 🔴 1201 | 703 | 517 | 693 | 718 | 475 | 683 | 631 | 832 |
| utree | 🟢 **333** | 370 | 426 | 437 | 406 | 472 | 431 | 409 | 386 | 🔴 611 |
| mandelbrot | 714 | 🟢 **329** | 559 | 🔴 1383 | 657 | 669 | – | 671 | 784 | – |
| spectralnorm | 481 | 501 | 464 | 🔴 1025 | 597 | 661 | – | 755 | 🟢 **401** | – |
| fannkuchredux | 877 | 689 | 761 | 759 | 838 | 🔴 1086 | – | 🔴 1079 | 🟢 **387** | – |

### Per workload: run time by threads

#### psum 20_000_000

sum of the Collatz steps of 1..n. Load 20.4–21.6, 2026-12-18 16:27. Java at 1 thread is left out until it is measured again: its first run used two threads. Measured again: Fledge release, Fledge fast, Rust, Go at 28: 2026-12-20 17:31, load 19.1; Fledge release, Fledge fast, Rust, Go at 1, 4, 8, 16: 2026-12-20 17:36, load 13.7; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:24, load 12.9; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:19, load 11.7; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:41, load 8.3; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:22, load 9.1.

![speedup](../charts/parallel-compiled-psum-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **2.77** | 🔴 4.31 | 🟢 **2.8** | 🟢 **2.8** | 🟢 **2.84** | 4.03 | – | 🔴 4.35 | 🔴 4.36 | 4.21 | 🟢 **2.8** |
| 4 threads | 🟢 **0.707** | 1.09 | 🟢 **0.699** | 🟢 **0.702** | 🟢 **0.713** | 1.01 | 🔴 1.15 | 🔴 1.15 | 1.11 | 1.06 | 🟢 **0.699** |
| 8 threads | 🟢 **0.359** | 0.553 | 🟢 **0.355** | 🟢 **0.354** | 0.363 | 0.516 | 🔴 0.615 | 🔴 0.616 | 0.578 | 0.533 | 🟢 **0.352** |
| 16 threads | 🟢 **0.185** | 0.286 | 0.192 | 0.192 | 0.194 | 0.275 | 🔴 0.408 | 0.39 | 0.33 | 0.297 | 🟢 **0.188** |
| 28 threads | 🟢 **0.134** | 0.2 | 0.149 | 0.154 | 0.142 | 0.216 | 🔴 0.417 | 0.346 | 0.264 | 0.221 | 0.15 |

#### pmap 100_000_000

n slots of floor(sqrt(i)), then their sum. Load 11.4–13.2, 2026-12-18 16:49. Java at 1 thread is left out until it is measured again: its first run used two threads. Measured again: Fledge release, Fledge fast, Rust, Go at 28: 2026-12-20 17:31, load 19.1; Fledge release, Fledge fast, Rust, Go at 1, 4, 8, 16: 2026-12-20 17:37, load 13.5; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:25, load 10.0; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:20, load 15.9; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:45, load 13.6; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:15, load 13.1.

![speedup](../charts/parallel-compiled-pmap-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 0.0777 | 0.0924 | 🟢 **0.073** | 🟢 **0.073** | 0.0875 | 0.122 | – | 0.226 | 🔴 0.446 | 0.145 | 0.117 |
| 4 threads | 🟢 **0.0298** | 0.0318 | 0.0358 | 0.0384 | 0.0378 | 0.0455 | 0.108 | 0.14 | 🔴 0.154 | 0.0501 | 0.0412 |
| 8 threads | 🟢 **0.0228** | 0.0238 | 0.0312 | 0.0353 | 0.0389 | 0.0285 | 0.114 | 🔴 0.164 | 0.156 | 0.0337 | 0.0278 |
| 16 threads | 🟢 **0.0254** | 🟢 **0.0258** | 0.0307 | 0.0382 | 0.0389 | 0.0313 | 0.126 | 🔴 0.197 | 0.121 | 0.0319 | 0.028 |
| 28 threads | 🟢 **0.031** | 0.0328 | 0.0347 | 0.0394 | 0.0474 | 0.0366 | 0.15 | 🔴 0.224 | 0.105 | 0.0389 | 0.0338 |

#### pipe 2_000_000

producer -> THREADS workers -> collector over channels. Load 13.0–18.4, 2026-12-18 19:54. Java at 1 thread is left out until it is measured again: its first run used two threads. Measured again: Fledge release, Fledge fast, Rust, Go at 1, 4, 8, 16, 28: 2026-12-20 17:31, load 14.5; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:25, load 11.6; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:20, load 15.9; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:42, load 13.4; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:25, load 15.4.

![speedup](../charts/parallel-compiled-pipe-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **0.155** | 0.168 | 0.562 | 0.474 | 0.481 | 0.26 | – | 0.249 | 🔴 0.897 | 0.646 | 0.466 |
| 4 threads | 🟢 **0.201** | 0.216 | 🔴 1.36 | 0.391 | 0.506 | 0.39 | 0.337 | 0.609 | 0.665 | 0.831 | 1.05 |
| 8 threads | 🟢 **0.25** | 🟢 **0.249** | 1.69 | 🔴 6.23 | 0.628 | 0.499 | 0.458 | 0.725 | 0.984 | 0.755 | 1.16 |
| 16 threads | 🟢 **0.231** | 0.273 | 🔴 4.14 | 2.49 | 0.683 | 0.573 | 0.646 | 0.922 | 1.33 | 0.632 | 0.984 |
| 28 threads | 🟢 **0.235** | 0.286 | 🔴 18.8 | 6.3 | 0.861 | 0.643 | 0.832 | 1.02 | 1.61 | 0.623 | 12 |

#### ptree 20

10 binary trees of depth n, fork-join build and count. Load 49.8–38.5, 2026-12-18 17:47. Ignores the thread limit (one thread or a number of its own), so only shown in the last row: Swift. Java at 1 thread is left out until it is measured again: its first run used two threads. Measured again: Fledge release, Fledge fast, Rust, Go at 28: 2026-12-20 17:31, load 21.1; Fledge release, Fledge fast, Rust, Go at 1, 4, 8, 16: 2026-12-20 17:37, load 13.5; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:25, load 11.2; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:20, load 15.4; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:21, load 8.0; Fledge release, Fledge fast, C, Rust, Zig at 1, 4, 8, 16, 28: 2026-12-24 04:02, load 12.8.

![speedup](../charts/parallel-compiled-ptree-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **0.158** | 0.296 | 1.03 | 0.912 | 0.565 | 0.585 | – | 0.597 | 🔴 1.3 | – | 🟢 **0.155** |
| 4 threads | 🟢 **0.0562** | 0.101 | 0.621 | 0.671 | 0.38 | 0.207 | 0.15 | 0.457 | 🔴 0.787 | – | 0.671 |
| 8 threads | 🟢 **0.0338** | 0.0558 | 0.601 | 0.637 | 0.335 | 0.145 | 0.14 | 0.367 | 0.671 | – | 🔴 1.06 |
| 16 threads | 🟢 **0.0281** | 0.038 | 0.603 | 0.573 | 0.3 | 0.117 | 0.15 | 0.321 | 0.771 | – | 🔴 1.95 |
| 28 threads | 🟢 **0.0392** | 0.044 | 0.742 | 0.558 | 0.299 | 0.181 | 0.163 | 0.344 | 1.66 | 🔴 4.96 | 2.54 |

#### psort 50_000_000

parallel sort of n 31-bit numbers (with 1 to 3 threads Fledge sorts through a second array and takes twice the memory of the table above). Load 9.8–18.2, 2026-12-18 19:33. Ignores the thread limit (one thread or a number of its own), so only shown in the last row: Swift. Java at 1 thread is left out until it is measured again: its first run used two threads. Measured again: Fledge release, Fledge fast, Rust, Go at 28: 2026-12-20 17:31, load 23.5; Fledge release, Fledge fast, Rust, Go at 1, 4, 8, 16: 2026-12-20 17:38, load 13.1; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:25, load 10.6; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:20, load 15.1; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:22, load 8.0; Fledge release, Fledge fast, C, C++, Rust at 1, 4, 8, 16, 28: 2026-12-23 06:43, load 14.9; Fledge release, Fledge fast, C, C++, Rust at 1, 4, 8, 16, 28: 2026-12-24 04:03, load 13.6.

![speedup](../charts/parallel-compiled-psort-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **0.249** | 0.28 | 2.38 | 2.94 | 1.23 | 3.89 | – | 3.33 | 🔴 4.42 | – | 1.47 |
| 4 threads | 🟢 **0.16** | 0.172 | 0.954 | 0.834 | 0.36 | 1.08 | 0.968 | 🔴 1.17 | 🔴 1.17 | – | 0.552 |
| 8 threads | 🟢 **0.107** | 🟢 **0.107** | 0.652 | 0.438 | 0.22 | 0.6 | 0.72 | 🔴 0.88 | 0.717 | – | 0.338 |
| 16 threads | 0.0907 | 🟢 **0.0864** | 0.567 | 0.236 | 0.168 | 0.382 | 0.4 | 🔴 0.782 | 0.486 | – | 0.228 |
| 28 threads | 0.108 | 🟢 **0.104** | 0.599 | 0.171 | 0.168 | 0.311 | 0.467 | 🔴 0.869 | 0.379 | 0.215 | 0.219 |

#### wcount 50_000_000

word count of a file of n words. Load 16.0–16.2, 2026-12-18 19:44. Java at 1 thread is left out until it is measured again: its first run used two threads. Measured again: Fledge release, Fledge fast, Rust, Go at 28: 2026-12-20 17:32, load 17.8; Fledge release, Fledge fast, Rust, Go at 1, 4, 8, 16: 2026-12-20 17:40, load 18.3; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:25, load 10.4; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:20, load 14.9; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:43, load 12.2; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:23, load 9.9; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-24 04:19, load 9.2.

![speedup](../charts/parallel-compiled-wcount-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **2.23** | 3.52 | 2.55 | 🔴 7.58 | 4.56 | 6.05 | – | 6.49 | 4.32 | 3.85 | 2.84 |
| 4 threads | 1.63 | 2.39 | 🟢 **1.14** | 🔴 3.92 | 1.72 | 2.4 | 2.45 | 2.43 | 1.73 | 1.5 | 🟢 **1.14** |
| 8 threads | 🟢 **0.863** | 1.2 | 1.1 | 🔴 3.72 | 1.42 | 2.14 | 1.84 | 1.93 | 1.36 | 1.1 | 0.965 |
| 16 threads | 🟢 **0.728** | 0.994 | 1.24 | 🔴 4.14 | 1.73 | 2.55 | 1.68 | 1.94 | 1.45 | 0.955 | 0.928 |
| 28 threads | 🟢 **0.78** | 1.05 | 1.42 | 🔴 5.12 | 2.47 | 3.72 | 2.02 | 2.5 | 1.88 | 1.04 | 1.1 |

#### utree 22

irregular task tree of depth n (work stealing). Load 15.6–23.5, 2026-12-18 18:32. Ignores the thread limit (one thread or a number of its own), so only shown in the last row: Swift. Java at 1 thread is left out until it is measured again: its first run used two threads. Measured again: Fledge release, Fledge fast, Rust, Go at 28: 2026-12-20 17:31, load 23.5; Fledge release, Fledge fast, Rust, Go at 1, 4, 8, 16: 2026-12-20 17:38, load 15.9; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:27, load 12.5; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 16:22, load 6.8; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 21:22, load 18.4; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:14, load 15.2.

![speedup](../charts/parallel-compiled-utree-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | Kotlin | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **3.25** | 4.74 | 3.37 | 🟢 **3.35** | 3.39 | 3.83 | – | 4 | 🔴 5.72 | – | 🟢 **3.33** |
| 4 threads | 🟢 **0.822** | 1.21 | 🟢 **0.842** | 🟢 **0.834** | 0.852 | 0.964 | 1.11 | 1.05 | 1.03 | – | 🔴 1.31 |
| 8 threads | 🟢 **0.417** | 0.611 | 🟢 **0.428** | 🟢 **0.421** | 0.432 | 0.491 | 0.51 | 0.587 | 0.612 | – | 🔴 0.897 |
| 16 threads | 🟢 **0.216** | 0.314 | 🟢 **0.221** | 🟢 **0.215** | 0.248 | 0.288 | 0.301 | 0.391 | 0.411 | – | 🔴 0.537 |
| 28 threads | 🟢 **0.162** | 0.231 | 0.193 | 🟢 **0.166** | 0.169 | 0.209 | 0.257 | 🔴 0.377 | 🔴 0.37 | 0.2 | 0.304 |

#### mandelbrot 16000

Benchmarks Game mandelbrot, published programs. Load 16.2–14.4, 2026-12-18 20:08. Ignores the thread limit (one thread or a number of its own), so only shown in the last row: C, Go, Java, C#, Swift. Measured again: Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:28, load 16.6; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:08, load 10.4; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:19, load 11.4.

![speedup](../charts/parallel-compiled-mandelbrot-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **2.33** | 🔴 4.36 | – | 4.15 | 🟢 **2.31** | – | – | – | – |
| 4 threads | 0.628 | 🔴 1.2 | – | 1.04 | 🟢 **0.582** | – | – | – | – |
| 8 threads | 0.317 | 🔴 0.606 | – | 0.528 | 🟢 **0.297** | – | – | – | – |
| 16 threads | 0.174 | 🔴 0.33 | – | 0.274 | 🟢 **0.156** | – | – | – | – |
| 28 threads | 0.13 | 0.263 | 🔴 11.1 | 0.222 | 🟢 **0.121** | 1.47 | 0.504 | 0.333 | 0.128 |

#### spectralnorm 5500

Benchmarks Game spectral-norm. Load 15.9–12.1, 2026-12-18 20:14. Ignores the thread limit (one thread or a number of its own), so only shown in the last row: C++, Go, Swift. Measured again: Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:31, load 12.0; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:09, load 10.1.

![speedup](../charts/parallel-compiled-spectralnorm-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **0.358** | 🔴 1.17 | 0.965 | – | 0.42 | – | 0.912 | 0.89 | – |
| 4 threads | 🟢 **0.0961** | 🔴 0.305 | 0.247 | – | 0.102 | – | 0.289 | 0.249 | – |
| 8 threads | 🟢 **0.052** | 0.159 | 0.127 | – | 0.0538 | – | 🔴 0.193 | 0.144 | – |
| 16 threads | 🟢 **0.0321** | 0.0871 | 0.091 | – | 0.0382 | – | 🔴 0.19 | 0.101 | – |
| 28 threads | 🟢 **0.0307** | 0.0758 | 0.0767 | 🔴 1.15 | 0.0519 | 0.207 | 0.205 | 0.106 | 0.875 |

#### fannkuchredux 12

Benchmarks Game fannkuch-redux. Load 13.5–11.6, 2026-12-18 20:16. Ignores the thread limit (one thread or a number of its own), so only shown in the last row: Go, Swift. Measured again: Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-21 15:31, load 11.4; Fledge release, Fledge fast at 1, 4, 8, 16, 28: 2026-12-22 08:09, load 9.6.

![speedup](../charts/parallel-compiled-fannkuchredux-speedup.svg)

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **13.8** | 🔴 19.8 | 17 | 17.8 | 15.9 | – | 19.1 | 17.9 | – |
| 4 threads | 🟢 **3.55** | 🔴 5.16 | 4.33 | 4.83 | 4.05 | – | 4.87 | 4.51 | – |
| 8 threads | 🟢 **1.82** | 2.6 | 🔴 2.9 | 2.46 | 2.05 | – | 2.52 | 2.28 | – |
| 16 threads | 🟢 **1.2** | 1.76 | 1.46 | 🔴 2.05 | 1.35 | – | 1.45 | 🟢 **1.17** | – |
| 28 threads | 🟢 **0.725** | 1.06 | 1.46 | 1.68 | 0.816 | 4.19 | 1.23 | 0.9 | 🔴 24.2 |

## Scripting languages

### Run time at 28 threads, seconds

<!-- chart: parallel-scripting-time-28 unit=" s" title="scripting: run time at 28 threads, s" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 9-38, best of 3" -->
![scripting: run time at 28 threads, s](../charts/parallel-scripting-time-28.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP | Lua |
|---|---:|---:|---:|---:|---:|---:|---:|
| psum 1_000_000 | 0.107 | 🟢 **0.0153** | 0.19 | 0.141 | 🔴 0.551 | 0.094 | – |
| pmap 10_000_000 | 🟢 **0.0127** | 0.0183 | 0.122 | 0.0585 | 🔴 0.245 | 0.0799 | – |
| pipe 200_000 | 0.0742 | 🟢 **0.03** | 4.52 | 🔴 4.92 | 3.45 | 0.72 | – |
| ptree 16 | 0.0526 | 🟢 **0.0344** | 0.135 | 0.0714 | 0.186 | 🔴 0.204 | – |
| psort 5_000_000 | 0.0309 | 🟢 **0.0182** | 0.198 | 0.134 | 🔴 1.27 | 0.466 | – |
| wcount 5_000_000 | 0.676 | 🟢 **0.395** | 🔴 2.81 | 2.36 | 🔴 2.74 | 2.4 | – |
| utree 16 | 0.0747 | 🟢 **0.0113** | 0.128 | 0.0749 | 🔴 0.442 | 0.0848 | – |
| mandelbrot 1000 | 0.0956 | 🟢 **0.0165** | 0.107 | 0.0635 | 🔴 0.726 | 0.242 | 0.195 |
| spectralnorm 1000 | 0.149 | 🟢 **0.0264** | 0.128 | 0.082 | 1.11 | 0.345 | 🔴 1.78 |
| fannkuchredux 10 | 0.0658 | 🟢 **0.0157** | 0.127 | 0.121 | 0.597 | – | 🔴 1.51 |

### Run time at 1 thread, seconds

<!-- chart: parallel-scripting-time-1 unit=" s" title="scripting: run time at 1 thread, s" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 9-38, best of 3" -->
![scripting: run time at 1 thread, s](../charts/parallel-scripting-time-1.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP | Lua |
|---|---:|---:|---:|---:|---:|---:|---:|
| psum 1_000_000 | 1.86 | 🟢 **0.191** | 1.54 | 2.46 | 🔴 5.89 | 0.516 | – |
| pmap 10_000_000 | 0.106 | 🟢 **0.0139** | 0.0907 | 0.0369 | 🔴 0.91 | 0.261 | – |
| pipe 200_000 | 0.28 | 🟢 **0.0243** | 0.307 | 0.179 | 🔴 3.83 | 0.411 | – |
| ptree 16 | 🔴 0.441 | 0.0878 | 0.0852 | 🟢 **0.0372** | 0.189 | 0.137 | – |
| psort 5_000_000 | 0.396 | 🟢 **0.0325** | 0.355 | 0.0643 | 🔴 3.05 | 0.923 | – |
| wcount 5_000_000 | 0.984 | 🟢 **0.405** | 2.49 | 🔴 3.22 | 2.28 | 2.06 | – |
| utree 16 | 1.24 | 🟢 **0.0802** | 0.135 | 0.106 | 🔴 4.92 | 0.384 | – |
| mandelbrot 1000 | 🔴 1.41 | 🟢 **0.0326** | 0.109 | 0.056 | – | – | – |
| spectralnorm 1000 | 🔴 2.1 | 🟢 **0.0551** | 0.1 | 0.058 | – | – | – |
| fannkuchredux 10 | 1.01 | 🟢 **0.13** | 0.229 | 0.159 | 🔴 2.54 | – | – |

### Speedup, 28 threads over 1 thread (higher is better)

<!-- chart: parallel-scripting-speedup unit="x" title="scripting: speedup 28 over 1 thread" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 9-38, best of 3" higher -->
![scripting: speedup 28 over 1 thread](../charts/parallel-scripting-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP |
|---|---:|---:|---:|---:|---:|---:|
| psum 1_000_000 | 🟢 **17.4** | 12.5 | 8.1 | 🟢 **17.5** | 10.7 | 🔴 5.5 |
| pmap 10_000_000 | 🟢 **8.3** | 0.8 | 0.7 | 🔴 0.6 | 3.7 | 3.3 |
| pipe 200_000 | 🟢 **3.8** | 0.8 | 0.1 | 🔴 0.0 | 1.1 | 0.6 |
| ptree 16 | 🟢 **8.4** | 2.6 | 0.6 | 🔴 0.5 | 1.0 | 0.7 |
| psort 5_000_000 | 🟢 **12.8** | 1.8 | 1.8 | 🔴 0.5 | 2.4 | 2.0 |
| wcount 5_000_000 | 🟢 **1.5** | 1.0 | 0.9 | 1.4 | 🔴 0.8 | 0.9 |
| utree 16 | 🟢 **16.7** | 7.1 | 🔴 1.1 | 1.4 | 11.1 | 4.5 |
| mandelbrot 1000 | 🟢 **14.8** | 2.0 | 1.0 | 🔴 0.9 | – | – |
| spectralnorm 1000 | 🟢 **14.2** | 2.1 | 0.8 | 🔴 0.7 | – | – |
| fannkuchredux 10 | 🟢 **15.3** | 8.3 | 1.8 | 🔴 1.3 | 4.3 | – |

### Peak memory at 28 threads, MB

<!-- chart: parallel-scripting-memory unit=" MB" title="scripting: peak memory at 28 threads, MB" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 9-38, best of 3" -->
![scripting: peak memory at 28 threads, MB](../charts/parallel-scripting-memory.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP | Lua |
|---|---:|---:|---:|---:|---:|---:|---:|
| psum | 11.1 | 🟢 **8.1** | 🔴 235.4 | 154.5 | 24.4 | 26.4 | – |
| pmap | 48.9 | 45.9 | 🔴 228.0 | 185.2 | 62.6 | 🟢 **26.6** | – |
| pipe | 10.7 | 🟢 **8.8** | 🔴 248.5 | 159.0 | 22.8 | 26.5 | – |
| ptree | 45.9 | 34.2 | 🔴 263.3 | 215.0 | 🟢 **24.7** | 26.3 | – |
| psort | 31.1 | 🟢 **30.0** | 🔴 288.1 | 204.6 | 88.9 | 232.5 | – |
| wcount | 661.3 | 645.0 | 1070.6 | 🔴 1786.0 | 🟢 **457.1** | 657.6 | – |
| utree | 14.8 | 🟢 **10.4** | 🔴 239.3 | 157.8 | 24.8 | 26.7 | – |
| mandelbrot | 70.3 | 21.8 | 🔴 249.5 | 149.8 | 48.6 | 26.0 | 🟢 **2.5** |
| spectralnorm | 20.7 | 22.4 | 🔴 280.5 | 156.2 | 38.8 | 26.3 | 🟢 **1.5** |
| fannkuchredux | 10.8 | 10.1 | 🔴 237.9 | 167.5 | 49.8 | – | 🟢 **1.5** |

### Size of the source, tokens

<!-- chart: parallel-scripting-tokens unit="" title="scripting: tokens of the source" caption="Apple M3 Ultra (20P+8E), macOS 15.6, 2026-12-18 – 2026-12-24, load 9-38, best of 3" -->
![scripting: tokens of the source](../charts/parallel-scripting-tokens.svg)

| | Node.js | Python | PHP | Lua |
|---|---:|---:|---:|---:|
| psum | 317 | 🟢 **165** | 🔴 406 | – |
| pmap | 303 | 🟢 **186** | 🔴 360 | – |
| pipe | 🔴 816 | 🟢 **263** | 659 | – |
| ptree | 433 | 🟢 **201** | 🔴 475 | – |
| psort | 🔴 908 | 🟢 **253** | 773 | – |
| wcount | 🔴 669 | 🟢 **306** | 🔴 651 | – |
| utree | 678 | 🟢 **376** | 🔴 916 | – |
| mandelbrot | 🔴 848 | 667 | 721 | 🟢 **469** |
| spectralnorm | 940 | 🟢 **268** | 🔴 1159 | 313 |
| fannkuchredux | 🔴 1264 | 710 | 1113 | 🟢 **454** |

### Per workload: run time by threads

#### psum 1_000_000

sum of the Collatz steps of 1..n. Load 21.6–22.5, 2026-12-18 16:30. Measured again: Fledge interp, Fledge run at 28: 2026-12-20 17:33, load 17.2; Fledge interp, Fledge run at 1, 4, 8, 16: 2026-12-20 17:43, load 17.5; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 15:35, load 16.2; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 21:23, load 17.0; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:25, load 15.2.

![speedup](../charts/parallel-scripting-psum-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP |
|---|---:|---:|---:|---:|---:|---:|
| 1 thread | 1.86 | 🟢 **0.191** | 1.54 | 2.46 | 🔴 5.89 | 0.516 |
| 4 threads | 0.481 | 🟢 **0.0533** | 0.433 | 0.58 | 🔴 1.56 | 0.173 |
| 8 threads | 0.246 | 🟢 **0.03** | 0.254 | 0.281 | 🔴 0.848 | 0.116 |
| 16 threads | 0.13 | 🟢 **0.0181** | 0.183 | 0.165 | 🔴 0.553 | 0.0961 |
| 28 threads | 0.107 | 🟢 **0.0153** | 0.19 | 0.141 | 🔴 0.551 | 0.094 |

#### pmap 10_000_000

n slots of floor(sqrt(i)), then their sum. Load 13.2–13.6, 2026-12-18 16:49. Measured again: Fledge interp, Fledge run at 28: 2026-12-20 17:33, load 17.2; Fledge interp, Fledge run at 1, 4, 8, 16: 2026-12-20 17:43, load 17.1; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 15:35, load 15.3; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 21:23, load 15.9; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:26, load 10.5.

![speedup](../charts/parallel-scripting-pmap-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP |
|---|---:|---:|---:|---:|---:|---:|
| 1 thread | 0.106 | 🟢 **0.0139** | 0.0907 | 0.0369 | 🔴 0.91 | 0.261 |
| 4 threads | 0.0317 | 🟢 **0.009** | 0.0801 | 0.0296 | 🔴 0.343 | 0.109 |
| 8 threads | 0.019 | 🟢 **0.0094** | 0.0829 | 0.0312 | 🔴 0.255 | 0.084 |
| 16 threads | 🟢 **0.0127** | 0.0152 | 0.0923 | 0.0417 | 🔴 0.223 | 0.0751 |
| 28 threads | 🟢 **0.0127** | 0.0183 | 0.122 | 0.0585 | 🔴 0.245 | 0.0799 |

#### pipe 200_000

producer -> THREADS workers -> collector over channels. Load 18.4–16.8, 2026-12-18 20:05. Measured again: Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-20 17:33, load 17.8; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 21:23, load 15.9; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:26, load 10.5.

![speedup](../charts/parallel-scripting-pipe-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP |
|---|---:|---:|---:|---:|---:|---:|
| 1 thread | 0.28 | 🟢 **0.0243** | 0.307 | 0.179 | 🔴 3.83 | 0.411 |
| 4 threads | 0.107 | 🟢 **0.0295** | 0.362 | 0.28 | 🔴 3.52 | 0.261 |
| 8 threads | 0.0839 | 🟢 **0.0324** | 0.97 | 0.56 | 🔴 3.33 | 0.703 |
| 16 threads | 0.0716 | 🟢 **0.0312** | 🔴 3.76 | 🔴 3.73 | 3.41 | 0.718 |
| 28 threads | 0.0742 | 🟢 **0.03** | 4.52 | 🔴 4.92 | 3.45 | 0.72 |

#### ptree 16

10 binary trees of depth n, fork-join build and count. Load 38.5–36.2, 2026-12-18 17:49. Measured again: Fledge interp, Fledge run at 28: 2026-12-20 17:33, load 17.2; Fledge interp, Fledge run at 1, 4, 8, 16: 2026-12-20 17:44, load 17.1; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 15:35, load 15.3; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 21:23, load 15.1; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:25, load 14.4; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-24 04:08, load 15.5.

![speedup](../charts/parallel-scripting-ptree-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP |
|---|---:|---:|---:|---:|---:|---:|
| 1 thread | 🔴 0.441 | 0.0878 | 0.0852 | 🟢 **0.0372** | 0.189 | 0.137 |
| 4 threads | 🔴 0.148 | 0.0416 | 0.0775 | 🟢 **0.0298** | 0.136 | 0.111 |
| 8 threads | 0.0818 | 🟢 **0.0268** | 0.0807 | 0.0345 | 🔴 0.129 | 0.123 |
| 16 threads | 0.0513 | 🟢 **0.0232** | 0.0963 | 0.0497 | 0.145 | 🔴 0.157 |
| 28 threads | 0.0526 | 🟢 **0.0344** | 0.135 | 0.0714 | 0.186 | 🔴 0.204 |

#### psort 5_000_000

parallel sort of n 31-bit numbers (with 1 to 3 threads Fledge sorts through a second array and takes twice the memory of the table above). Load 18.2–14.4, 2026-12-18 19:35. Measured again: Fledge interp, Fledge run at 28: 2026-12-20 17:33, load 17.2; Fledge interp, Fledge run at 1, 4, 8, 16: 2026-12-20 17:44, load 17.0; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 21:23, load 14.9; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:25, load 15.2; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-23 07:27, load 16.7; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-24 04:08, load 15.3.

![speedup](../charts/parallel-scripting-psort-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP |
|---|---:|---:|---:|---:|---:|---:|
| 1 thread | 0.396 | 🟢 **0.0325** | 0.355 | 0.0643 | 🔴 3.05 | 0.923 |
| 4 threads | 0.117 | 🟢 **0.0186** | 0.188 | 0.0868 | 🔴 1.37 | 0.421 |
| 8 threads | 0.0636 | 🟢 **0.0145** | 0.165 | 0.0957 | 🔴 1.17 | 0.376 |
| 16 threads | 0.0379 | 🟢 **0.0158** | 0.167 | 0.108 | 🔴 1.14 | 0.399 |
| 28 threads | 0.0309 | 🟢 **0.0182** | 0.198 | 0.134 | 🔴 1.27 | 0.466 |

#### wcount 5_000_000

word count of a file of n words. Load 16.2–12.6, 2026-12-18 19:51. Measured again: Fledge interp, Fledge run at 28: 2026-12-20 17:33, load 16.6; Fledge interp, Fledge run at 1, 4, 8, 16: 2026-12-20 17:44, load 16.8; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 21:24, load 14.7; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:26, load 13.1; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-24 04:20, load 11.6.

![speedup](../charts/parallel-scripting-wcount-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP |
|---|---:|---:|---:|---:|---:|---:|
| 1 thread | 0.984 | 🟢 **0.405** | 2.49 | 🔴 3.22 | 2.28 | 2.06 |
| 4 threads | 0.831 | 🟢 **0.413** | 🔴 2.05 | 🔴 2.1 | 1.94 | 🔴 2.09 |
| 8 threads | 0.626 | 🟢 **0.337** | 🔴 2.21 | 2.16 | 🔴 2.23 | 🔴 2.22 |
| 16 threads | 0.624 | 🟢 **0.363** | 🔴 2.45 | 2.23 | 🔴 2.5 | 2.35 |
| 28 threads | 0.676 | 🟢 **0.395** | 🔴 2.81 | 2.36 | 🔴 2.74 | 2.4 |

#### utree 16

irregular task tree of depth n (work stealing). Load 23.5–19.7, 2026-12-18 18:35. Measured again: Fledge interp, Fledge run at 28: 2026-12-20 17:33, load 17.2; Fledge interp, Fledge run at 1, 4, 8, 16: 2026-12-20 17:44, load 17.0; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 21:24, load 14.7; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:26, load 10.3.

![speedup](../charts/parallel-scripting-utree-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP |
|---|---:|---:|---:|---:|---:|---:|
| 1 thread | 1.24 | 🟢 **0.0802** | 0.135 | 0.106 | 🔴 4.92 | 0.384 |
| 4 threads | 0.32 | 🟢 **0.0252** | 0.0917 | 0.0513 | 🔴 1.33 | 0.14 |
| 8 threads | 0.165 | 🟢 **0.0162** | 0.0868 | 0.0461 | 🔴 0.743 | 0.0998 |
| 16 threads | 0.0908 | 🟢 **0.0121** | 0.0956 | 0.0577 | 🔴 0.461 | 0.083 |
| 28 threads | 0.0747 | 🟢 **0.0113** | 0.128 | 0.0749 | 🔴 0.442 | 0.0848 |

#### mandelbrot 1000

Benchmarks Game mandelbrot, published programs. Load 14.4–15.7, 2026-12-18 20:14. Ignores the thread limit (one thread or a number of its own), so only shown in the last row: Python, PHP, Lua. Measured again: Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 15:35, load 14.6; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:15, load 12.7; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:20, load 8.9.

![speedup](../charts/parallel-scripting-mandelbrot-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP | Lua |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🔴 1.41 | 🟢 **0.0326** | 0.109 | 0.056 | – | – | – |
| 4 threads | 🔴 0.433 | 🟢 **0.0194** | 0.0787 | 0.034 | – | – | – |
| 8 threads | 🔴 0.228 | 🟢 **0.0174** | 0.0769 | 0.0333 | – | – | – |
| 16 threads | 🔴 0.119 | 🟢 **0.0164** | 0.087 | 0.0464 | – | – | – |
| 28 threads | 0.0956 | 🟢 **0.0165** | 0.107 | 0.0635 | 🔴 0.726 | 0.242 | 0.195 |

#### spectralnorm 1000

Benchmarks Game spectral-norm. Load 12.1–13.0, 2026-12-18 20:15. Ignores the thread limit (one thread or a number of its own), so only shown in the last row: Python, PHP, Lua. Measured again: Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 15:35, load 14.6; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:15, load 12.6.

![speedup](../charts/parallel-scripting-spectralnorm-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP | Lua |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 🔴 2.1 | 🟢 **0.0551** | 0.1 | 0.058 | – | – | – |
| 4 threads | 🔴 0.561 | 🟢 **0.0276** | 0.0787 | 0.0372 | – | – | – |
| 8 threads | 🔴 0.296 | 🟢 **0.0232** | 0.0791 | 0.0374 | – | – | – |
| 16 threads | 🔴 0.172 | 🟢 **0.0241** | 0.0953 | 0.0508 | – | – | – |
| 28 threads | 0.149 | 🟢 **0.0264** | 0.128 | 0.082 | 1.11 | 0.345 | 🔴 1.78 |

#### fannkuchredux 10

Benchmarks Game fannkuch-redux. Load 11.6–11.3, 2026-12-18 20:28. Ignores the thread limit (one thread or a number of its own), so only shown in the last row: PHP, Lua. Failed or timed out: PHP. Measured again: Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-21 15:35, load 13.9; Fledge interp, Fledge run at 1, 4, 8, 16, 28: 2026-12-22 08:16, load 13.2.

![speedup](../charts/parallel-scripting-fannkuchredux-speedup.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PHP | Lua |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1 thread | 1.01 | 🟢 **0.13** | 0.229 | 0.159 | 🔴 2.54 | – | – |
| 4 threads | 0.264 | 🟢 **0.039** | 0.114 | 0.0625 | 🔴 0.959 | – | – |
| 8 threads | 0.136 | 🟢 **0.0233** | 0.0967 | 0.0527 | 🔴 0.647 | – | – |
| 16 threads | 0.0946 | 🟢 **0.0188** | 0.1 | 0.0757 | 🔴 0.523 | – | – |
| 28 threads | 0.0658 | 🟢 **0.0157** | 0.127 | 0.121 | 0.597 | – | 🔴 1.51 |

<!-- /results -->
