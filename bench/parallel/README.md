# Multithreaded benchmarks

The same parallel workloads in Fledge and in other languages, each written with the language's own idiomatic
parallelism, timed at 1, 4, 8, 16 and 28 threads on the 28 cores of this Mac (20 performance + 8 efficiency).
Compiled and scripting languages are in separate tables, with the marks (🟢 best, 🔴 worst, 3% ties) and charts of
bench/marks.py and bench/charts.py; each workload also gets a speedup curve.

`bench.py` builds, checks and times everything (see its docstring); `ref.py` is the definition of every workload
in plain serial Python and prints the expected output at any size.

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
bench/public/clbg/fdg): mandelbrot 16000, spectral-norm 5500, binary-trees 21, fannkuch-redux 12, k-nucleotide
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

<!-- results -->

Not measured yet.

<!-- /results -->
