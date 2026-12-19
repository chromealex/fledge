# Losses: rows where Fledge is not the best

Made by `python3 bench/losses.py > bench/LOSSES.md` from the tables of README.md, bench/modules/README.md and
bench/*/README.md. Fledge = `fledge --release` in compiled tables, the best Fledge mode (run, interp) in
interpreter and scripting tables. Gap = Fledge / best (best / Fledge where higher is better). Rows within the
tie tolerance of marks.py are 🟢 and not listed. Load = load average while the table was measured.

Baseline for 1.0: every table measured again on 18 December 2026 after all feature branches were merged
(integration commit 3a139f9), Apple M3 Ultra, macOS 15.6, with other software and agents running; best of 5
where the runner has --min, else median of 5 (scripting, generics, f32, shaders, jobs, llm, mail, websocket).
Not measured again: the old 2-core Xeon table (left out here), source tokens of the module tables.

483 rows in all. Three lists: speed (run time, throughput, latency, build time), memory, size.

## Speed: run time, throughput, latency, build time (216 rows)

| # | gap | table | row | Fledge | best | best is | load |
|---:|---:|---|---|---:|---:|---|---:|
| 1 | 65.57x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | fib(42) | 52 | 0.793 | Java | 14 |
| 2 | 62.05x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | sieve, 50M | 52 | 0.838 | Java | 14 |
| 3 | 59.79x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | collatz, 5M | 51 | 0.853 | Java | 14 |
| 4 | 53.44x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | matrix multiply, 800x800 | 52 | 0.973 | Java | 14 |
| 5 | 47.51x | bench/parallel/README.md: Per workload: run time by threads | 16 threads | 25.8 | 0.543 | Go | 10-50 |
| 6 | 46.46x | README.md: Threads | pipe | 28.2 | 0.607 | Rust | ? |
| 7 | 46.46x | bench/parallel/README.md: Compiled languages: Run time at 28 threads, seconds | pipe 2_000_000 | 28.2 | 0.607 | Rust | 10 |
| 8 | 46.46x | bench/parallel/README.md: Per workload: run time by threads | 28 threads | 28.2 | 0.607 | Rust | 10-50 |
| 9 | 44.81x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | text | 69 | 1.54 | Java | 14 |
| 10 | 38.13x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | pipeline | 53 | 1.39 | Java | 14 |
| 11 | 36.73x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | trees | 72 | 1.96 | Java | 14 |
| 12 | 34.33x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | words | 69 | 2.01 | Java | 14 |
| 13 | 29.05x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | sort | 70 | 2.41 | Java | 14 |
| 14 | 22.81x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | n-body, 5M steps | 52 | 2.28 | Java | 14 |
| 15 | 9.88x | bench/parallel/README.md: Compiled languages: Speedup, 28 threads over 1 thread (higher is better) | psort 50_000_000 | 1.7 | 16.8 | C++ | 10 |
| 16 | 6.17x | bench/modules/README.md: terminal, interpreters: run time, seconds | progress, 1M | 0.214 (fledge run) | 0.0347 | luajit | 22.4 |
| 17 | 5.87x | bench/parallel/README.md: Per workload: run time by threads | 8 threads | 2.69 | 0.458 | Java | 10-50 |
| 18 | 5.50x | bench/parallel/README.md: Scripting languages: Speedup, 28 threads over 1 thread (higher is better) | pipe 200_000 | 0.2 (Fledge interp) | 1.1 | Python | 11 |
| 19 | 5.20x | README.md: Threads | mandelbrot | 0.629 | 0.121 | Rust | ? |
| 20 | 5.20x | bench/parallel/README.md: Compiled languages: Run time at 28 threads, seconds | mandelbrot 16000 | 0.629 | 0.121 | Rust | 10 |
| 21 | 5.20x | bench/parallel/README.md: Per workload: run time by threads | 28 threads | 0.629 | 0.121 | Rust | 10-50 |
| 22 | 5.07x | bench/parallel/README.md: Per workload: run time by threads | 4 threads | 2.95 | 0.582 | Rust | 10-50 |
| 23 | 5.06x | bench/parallel/README.md: Compiled languages: Run time at 1 thread, seconds | mandelbrot 16000 | 11.7 | 2.31 | Rust | 10 |
| 24 | 5.06x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 11.7 | 2.31 | Rust | 10-50 |
| 25 | 5.05x | bench/parallel/README.md: Per workload: run time by threads | 8 threads | 1.5 | 0.297 | Rust | 10-50 |
| 26 | 5.00x | bench/embed/README.md: Embedded interpreters: game-script work | start and load the script | 0.5 (Fledge interp) | 0.1 | Lua 5.5 | 11-21 |
| 27 | 4.94x | bench/parallel/README.md: Per workload: run time by threads | 16 threads | 0.771 | 0.156 | Rust | 10-50 |
| 28 | 4.94x | bench/parallel/README.md: Compiled languages: Run time at 1 thread, seconds | pipe 2_000_000 | 1.23 | 0.249 | Kotlin | 10 |
| 29 | 4.94x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 1.23 | 0.249 | Kotlin | 10-50 |
| 30 | 4.67x | bench/parallel/README.md: Compiled languages: Speedup, 28 threads over 1 thread (higher is better) | pmap 100_000_000 | 0.9 | 4.2 | C# | 10 |
| 31 | 4.40x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | words | 110 | 25 | C | 14 |
| 32 | 4.15x | bench/modules/README.md: c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up) | text | 22.8 (fledge run) | 5.5 | luajit | 9.1 |
| 33 | 4.07x | bench/parallel/README.md: Per workload: run time by threads | 4 threads | 1.37 | 0.337 | Java | 10-50 |
| 34 | 3.98x | bench/embed/README.md: Embedded interpreters: game-script work | host → script, 1M calls | 88.7 (Fledge interp) | 22.3 | Lua 5.5 | 11-21 |
| 35 | 3.94x | bench/parallel/README.md: Scripting languages: Run time at 28 threads, seconds | pipe 200_000 | 2.84 (Fledge run) | 0.72 | PHP | 11 |
| 36 | 3.94x | bench/parallel/README.md: Per workload: run time by threads | 28 threads | 2.84 (Fledge run) | 0.72 | PHP | 11-38 |
| 37 | 3.45x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | sort | 83.2 | 24.1 | C | 14 |
| 38 | 3.38x | bench/parallel/README.md: Per workload: run time by threads | 16 threads | 2.43 (Fledge run) | 0.718 | PHP | 11-38 |
| 39 | 3.29x | bench/parallel/README.md: Per workload: run time by threads | 4 threads | 0.336 | 0.102 | Rust | 10-50 |
| 40 | 3.18x | bench/parallel/README.md: Per workload: run time by threads | 8 threads | 0.171 | 0.0538 | Rust | 10-50 |
| 41 | 3.15x | bench/modules/README.md: encoding: Interpreters: run time, seconds (fledge run includes compiling to machine code) | numbers | 0.0894 (fledge run) | 0.0284 | bun | 13.8 |
| 42 | 3.14x | bench/parallel/README.md: Compiled languages: Run time at 1 thread, seconds | spectralnorm 5500 | 1.32 | 0.42 | Rust | 10 |
| 43 | 3.14x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 1.32 | 0.42 | Rust | 10-50 |
| 44 | 3.08x | README.md: Threads | pmap | 0.104 | 0.0338 | Zig | ? |
| 45 | 3.08x | bench/parallel/README.md: Compiled languages: Run time at 28 threads, seconds | pmap 100_000_000 | 0.104 | 0.0338 | Zig | 10 |
| 46 | 3.08x | bench/parallel/README.md: Per workload: run time by threads | 28 threads | 0.104 | 0.0338 | Zig | 10-50 |
| 47 | 2.90x | bench/parallel/README.md: Per workload: run time by threads | 16 threads | 0.0811 | 0.028 | Zig | 10-50 |
| 48 | 2.80x | bench/modules/README.md: sqlite: Compiled: run time, seconds | query | 0.181 | 0.0647 | Swift | 11 |
| 49 | 2.80x | bench/modules/README.md: fs: Compiled: run time, seconds | walk | 0.0677 | 0.0242 | c | 17.1 |
| 50 | 2.75x | bench/modules/README.md: fs: Interpreters: run time, seconds (fledge run includes compiling to machine code) | copy | 3.02 (fledge run) | 1.1 | bun | 17.1 |
| 51 | 2.72x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | trees | 9.23 | 3.39 | Zig fast | 14 |
| 52 | 2.69x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | text | 105 | 39 | C | 14 |
| 53 | 2.61x | bench/threads/README.md: Run time, seconds | pipe | 1.4 | 0.537 | rust crossbeam | 34.7 |
| 54 | 2.58x | bench/generics/README.md: Build time of the benchmark, milliseconds | optimised build | 178 | 69 | C | 9 |
| 55 | 2.56x | bench/modules/README.md: crypto: Interpreters: run time, seconds | hash | 1 (fledge interp) | 0.39 | python | 11 |
| 56 | 2.48x | bench/parallel/README.md: Per workload: run time by threads | 16 threads | 0.0948 | 0.0382 | Rust | 10-50 |
| 57 | 2.38x | README.md: Run time, Apple M3 Ultra | matrix multiply, 800x800 | 0.0792 | 0.0333 | ASM ARM opt | 14 |
| 58 | 2.34x | bench/parallel/README.md: Scripting languages: Run time at 1 thread, seconds | ptree 16 | 0.087 (Fledge run) | 0.0372 | Bun | 11 |
| 59 | 2.34x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 0.087 (Fledge run) | 0.0372 | Bun | 11-38 |
| 60 | 2.25x | bench/modules/README.md: config: Interpreters: run time, seconds (fledge run includes compiling to machine code) | env | 0.134 (fledge run) | 0.0595 | bun | 9.4 |
| 61 | 2.21x | bench/modules/README.md: json: Interpreters: run time, seconds (fledge run includes compiling to machine code) | write | 0.113 (fledge run) | 0.0511 | bun | 26.8 |
| 62 | 2.18x | bench/parallel/README.md: Compiled languages: Speedup, 28 threads over 1 thread (higher is better) | wcount 50_000_000 | 1.7 | 3.7 | Swift | 10 |
| 63 | 2.10x | bench/shaders/real/README.md: Results: GPU time, ms | easu 1080p | 0.269 | 0.128 | slang | 10 |
| 64 | 2.08x | README.md: Threads | wcount | 2.16 | 1.04 | Swift | ? |
| 65 | 2.08x | bench/parallel/README.md: Compiled languages: Run time at 28 threads, seconds | wcount 50_000_000 | 2.16 | 1.04 | Swift | 10 |
| 66 | 2.08x | bench/parallel/README.md: Per workload: run time by threads | 28 threads | 2.16 | 1.04 | Swift | 10-50 |
| 67 | 1.98x | bench/modules/README.md: terminal, interpreters: run time, seconds | style, 1M | 0.275 (fledge run) | 0.139 | bun | 22.4 |
| 68 | 1.97x | bench/modules/README.md: jobs: Interpreters: run time, seconds | 1,000,000 tasks | 0.747 (fledge run) | 0.38 | node | 11 |
| 69 | 1.95x | README.md: Build time of minidb against C#, Java, Kotlin, Go, Swift, Zig | optimised build after a change in one file | 398 | 204 | Rust | 23 |
| 70 | 1.93x | README.md: Run time, Apple M3 Ultra | words | 0.17 | 0.0882 | C | 14 |
| 71 | 1.93x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | words | 0.17 | 0.0882 | C | 14 |
| 72 | 1.89x | bench/jobs/README.md: Run time, seconds | ring | 0.54 | 0.286 | rust crossbeam | 19.8 |
| 73 | 1.88x | bench/modules/README.md: json: Interpreters: run time, seconds (fledge run includes compiling to machine code) | parse | 0.078 (fledge run) | 0.0416 | bun | 26.8 |
| 74 | 1.83x | bench/threads/README.md: Run time, seconds | pmap | 0.0761 | 0.0416 | rust std::thread | 34.7 |
| 75 | 1.81x | bench/parallel/README.md: Per workload: run time by threads | 16 threads | 1.68 | 0.928 | Zig | 10-50 |
| 76 | 1.81x | bench/generics/README.md: Run time of generic code, seconds | `Stack[T]` with `T?`, 53M push and pop | 0.208 | 0.115 | C | 9 |
| 77 | 1.69x | bench/modules/README.md: config: Interpreters: run time, seconds (fledge run includes compiling to machine code) | toml | 0.0774 (fledge run) | 0.0457 | bun | 9.4 |
| 78 | 1.64x | bench/modules/README.md: regex: Compiled: run time, seconds | captures | 0.055 | 0.0335 | c | 14.9 |
| 79 | 1.63x | bench/modules/README.md: process: Interpreters: run time, seconds (fledge run includes compiling to machine code) | capture | 0.141 (fledge run) | 0.0863 | bun | 10.1 |
| 80 | 1.61x | README.md: Threads | spectralnorm | 0.0836 | 0.0519 | Rust | ? |
| 81 | 1.61x | bench/parallel/README.md: Compiled languages: Run time at 28 threads, seconds | spectralnorm 5500 | 0.0836 | 0.0519 | Rust | 10 |
| 82 | 1.61x | bench/parallel/README.md: Per workload: run time by threads | 28 threads | 0.0836 | 0.0519 | Rust | 10-50 |
| 83 | 1.59x | bench/modules/README.md: image: run time, seconds | png-read | 0.151 | 0.095 | rust image | 19.0 |
| 84 | 1.58x | bench/modules/README.md: json: Interpreters: run time, seconds (fledge run includes compiling to machine code) | read | 0.0637 (fledge run) | 0.0403 | bun | 26.8 |
| 85 | 1.58x | README.md: Benchmark index: Real shaders | easu 4K | 0.744 | 0.471 | slang | 10 |
| 86 | 1.58x | bench/shaders/real/README.md: Results: GPU time, ms | easu 4K | 0.744 | 0.471 | slang | 10 |
| 87 | 1.57x | bench/modules/README.md: process: Interpreters: run time, seconds (fledge run includes compiling to machine code) | spawn | 2.17 (fledge interp) | 1.38 | bun | 10.1 |
| 88 | 1.57x | bench/parallel/README.md: Per workload: run time by threads | 8 threads | 0.0437 | 0.0278 | Go, Zig | 10-50 |
| 89 | 1.56x | bench/modules/README.md: image, interpreters: run time, seconds | jpeg-write | 0.198 (fledge interp) | 0.127 | python | 16.4 |
| 90 | 1.55x | README.md: Run time, Apple M3 Ultra | collatz, 5M | 0.659 | 0.425 | ASM ARM opt | 14 |
| 91 | 1.53x | bench/embed/README.md: Embedded interpreters: game-script work | 1M string events (dispatch on the name, some text building) | 152.2 (Fledge interp) | 99.7 | Lua 5.5 | 11-21 |
| 92 | 1.52x | bench/parallel/README.md: Per workload: run time by threads | 8 threads | 1.47 | 0.965 | Zig | 10-50 |
| 93 | 1.51x | bench/modules/README.md: http: Server, compiled: latency under load, ms | JSON p99 | 0.98 | 0.65 | Zig | 11 |
| 94 | 1.49x | bench/parallel/README.md: Per workload: run time by threads | 4 threads | 1.7 | 1.14 | C, Zig | 10-50 |
| 95 | 1.49x | bench/modules/README.md: json: Compiled: run time, seconds | parse | 0.0474 | 0.0318 | C# AOT | 26.8 |
| 96 | 1.48x | bench/parallel/README.md: Compiled languages: Run time at 1 thread, seconds | wcount 50_000_000 | 3.78 | 2.55 | C | 10 |
| 97 | 1.48x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 3.78 | 2.55 | C | 10-50 |
| 98 | 1.48x | bench/modules/README.md: terminal: run time, seconds | style, 1M | 0.16 | 0.108 | c | 13.5 |
| 99 | 1.48x | README.md: Start-up: hello world | hello world | 3.42 (Fledge interp) | 2.31 | LuaJIT | 8 |
| 100 | 1.47x | bench/modules/README.md: image: run time, seconds | jpeg-read | 0.0755 | 0.0512 | rust image | 19.0 |
| 101 | 1.44x | bench/modules/README.md: terminal: run time, seconds | progress, 1M | 0.126 | 0.0873 | c | 13.5 |
| 102 | 1.44x | bench/modules/README.md: math: Interpreters: run time, seconds (fledge run includes compiling to machine code) | trig | 0.136 (fledge run) | 0.0944 | luajit | 12.7 |
| 103 | 1.37x | bench/modules/README.md: math: Interpreters: run time, seconds (fledge run includes compiling to machine code) | explog | 0.0959 (fledge run) | 0.0698 | luajit | 12.7 |
| 104 | 1.37x | bench/modules/README.md: http: Server, compiled: latency under load, ms | hello p99 | 0.85 | 0.62 | Zig | 11 |
| 105 | 1.37x | bench/modules/README.md: json: Compiled: run time, seconds | write | 0.0572 | 0.0418 | rust | 26.8 |
| 106 | 1.34x | bench/parallel/README.md: Compiled languages: Run time at 1 thread, seconds | pmap 100_000_000 | 0.0976 | 0.073 | C, C++ | 10 |
| 107 | 1.34x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 0.0976 | 0.073 | C, C++ | 10-50 |
| 108 | 1.33x | bench/modules/README.md: c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up) | add | 1.2 (fledge run) | 0.9 | luajit | 9.1 |
| 109 | 1.33x | README.md: Run time, Apple M3 Ultra | sieve, 50M | 0.157 | 0.118 | ASM ARM opt | 14 |
| 110 | 1.32x | bench/shaders/real/README.md: Results: GPU time, ms | cas 1080p | 0.099 | 0.075 | rust-gpu | 10 |
| 111 | 1.32x | bench/modules/README.md: llm: Interpreters: run time, seconds | stream, 200,000 pieces | 0.079 (fledge run) | 0.06 | bun | 15 |
| 112 | 1.30x | bench/modules/README.md: crypto: Compiled: run time, seconds | sign | 1.63 | 1.25 | rust | 11 |
| 113 | 1.30x | bench/modules/README.md: postgres: Interpreters: run time, seconds | query | 0.147 (fledge run) | 0.113 | php | 12 |
| 114 | 1.29x | bench/modules/README.md: csv: Interpreters: run time, seconds (fledge run includes compiling to machine code) | write | 0.335 (fledge run) | 0.259 | php | 14.5 |
| 115 | 1.28x | bench/parallel/README.md: Per workload: run time by threads | 16 threads | 1.5 | 1.17 | C# | 10-50 |
| 116 | 1.28x | bench/parallel/README.md: Scripting languages: Run time at 1 thread, seconds | spectralnorm 1000 | 0.0743 (Fledge run) | 0.058 | Bun | 11 |
| 117 | 1.28x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 0.0743 (Fledge run) | 0.058 | Bun | 11-38 |
| 118 | 1.27x | bench/modules/README.md: postgres: Compiled: run time, seconds | query | 0.0639 | 0.0503 | c | 12 |
| 119 | 1.24x | bench/modules/README.md: image: run time, seconds | png-write | 0.149 | 0.12 | rust image | 19.0 |
| 120 | 1.22x | bench/modules/README.md: window: run time, seconds | shapes, 1000 frames | 0.28 | 0.23 | c | 31.4 |
| 121 | 1.22x | bench/modules/README.md: window: time per frame, ms | shapes | 0.28 | 0.23 | c | 31.4 |
| 122 | 1.21x | README.md: Benchmark index: Real shaders | taa | 19.9 | 16.5 | original | 10 |
| 123 | 1.21x | bench/shaders/real/README.md: Results: compile time, ms | taa | 19.9 | 16.5 | original | 10 |
| 124 | 1.20x | bench/parallel/README.md: Compiled languages: Run time at 1 thread, seconds | ptree 20 | 0.2 | 0.167 | Zig | 10 |
| 125 | 1.20x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 0.2 | 0.167 | Zig | 10-50 |
| 126 | 1.19x | bench/modules/README.md: encoding: Interpreters: run time, seconds (fledge run includes compiling to machine code) | hex | 0.0352 (fledge interp) | 0.0295 | bun | 13.8 |
| 127 | 1.19x | bench/modules/README.md: points (value structs): Compiled: run time, seconds | 1000k points x 50 | 0.0921 | 0.0773 | rust | 31.8 |
| 128 | 1.19x | bench/parallel/README.md: Per workload: run time by threads | 4 threads | 0.0426 | 0.0358 | C | 10-50 |
| 129 | 1.18x | bench/modules/README.md: encoding: Interpreters: run time, seconds (fledge run includes compiling to machine code) | base64 | 0.0355 (fledge interp) | 0.03 | bun | 13.8 |
| 130 | 1.17x | bench/modules/README.md: http: Server, compiled: latency under load, ms | JSON p50 | 0.54 | 0.46 | Zig | 11 |
| 131 | 1.17x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | text | 0.105 | 0.0899 | Zig fast | 14 |
| 132 | 1.16x | bench/parallel/README.md: Per workload: run time by threads | 4 threads | 0.955 | 0.825 | Rust | 10-50 |
| 133 | 1.15x | bench/modules/README.md: crypto: Compiled: run time, seconds | hash | 0.925 | 0.803 | rust | 11 |
| 134 | 1.15x | bench/modules/README.md: regex: Compiled: run time, seconds | ips | 0.113 | 0.0982 | rust | 14.9 |
| 135 | 1.14x | README.md: Benchmark index: Real shaders | tonemap | 13.9 | 12.2 | original | 10 |
| 136 | 1.14x | bench/shaders/real/README.md: Results: compile time, ms | tonemap | 13.9 | 12.2 | original | 10 |
| 137 | 1.14x | bench/modules/README.md: regex: Interpreters: run time, seconds (fledge run includes compiling to machine code) | captures | 0.0607 (fledge run) | 0.0534 | bun | 14.9 |
| 138 | 1.14x | bench/modules/README.md: llm: Interpreters: run time, seconds | 2,000 requests | 0.134 (fledge interp) | 0.118 | bun | 15 |
| 139 | 1.13x | README.md: Threads | fannkuchredux | 0.923 | 0.816 | Rust | ? |
| 140 | 1.13x | bench/parallel/README.md: Compiled languages: Run time at 28 threads, seconds | fannkuchredux 12 | 0.923 | 0.816 | Rust | 10 |
| 141 | 1.13x | bench/parallel/README.md: Per workload: run time by threads | 28 threads | 0.923 | 0.816 | Rust | 10-50 |
| 142 | 1.13x | bench/modules/README.md: collections: Compiled: run time, seconds | counter | 0.0343 | 0.0304 | c++ | 12.9 |
| 143 | 1.13x | bench/modules/README.md: crypto: Interpreters: run time, seconds | encrypt | 0.361 (fledge interp) | 0.32 | php | 11 |
| 144 | 1.13x | bench/modules/README.md: crypto: Compiled: run time, seconds | encrypt | 0.284 | 0.252 | c | 11 |
| 145 | 1.13x | bench/modules/README.md: sqlite: Compiled: run time, seconds | insert | 0.0726 | 0.0645 | Zig | 11 |
| 146 | 1.12x | bench/parallel/README.md: Per workload: run time by threads | 8 threads | 0.464 | 0.415 | Rust | 10-50 |
| 147 | 1.12x | bench/modules/README.md: mail: Compiled: run time, seconds | 200 messages | 0.038 | 0.034 | rust | 12 |
| 148 | 1.12x | bench/parallel/README.md: Per workload: run time by threads | 4 threads | 0.0333 (Fledge run) | 0.0298 | Bun | 11-38 |
| 149 | 1.12x | bench/modules/README.md: http: Server, compiled: requests per second | JSON, 10 items | 120874 | 134846 | Zig | 11 |
| 150 | 1.11x | bench/modules/README.md: regex: Compiled: run time, seconds | ignorecase | 0.0415 | 0.0373 | rust | 14.9 |
| 151 | 1.11x | README.md: Benchmark index: Real shaders | bloom_down | 706 | 637 | slang | 10 |
| 152 | 1.11x | bench/parallel/README.md: Compiled languages: Run time at 1 thread, seconds | fannkuchredux 12 | 17.6 | 15.9 | Rust | 10 |
| 153 | 1.11x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 17.6 | 15.9 | Rust | 10-50 |
| 154 | 1.10x | bench/modules/README.md: math: Compiled: run time, seconds | trig | 0.0939 | 0.0851 | rust | 12.7 |
| 155 | 1.10x | bench/parallel/README.md: Per workload: run time by threads | 16 threads | 0.236 | 0.214 | Rust | 10-50 |
| 156 | 1.10x | bench/shaders/real/README.md: Results: GPU time, ms | tonemap 1080p | 0.088 | 0.08 | slang via SPIR-V | 10 |
| 157 | 1.10x | bench/parallel/README.md: Compiled languages: Speedup, 28 threads over 1 thread (higher is better) | utree 22 | 18.4 | 20.2 | C++, Rust | 10 |
| 158 | 1.10x | bench/parallel/README.md: Per workload: run time by threads | 8 threads | 2.25 | 2.05 | Rust | 10-50 |
| 159 | 1.10x | bench/modules/README.md: random: Compiled: run time, seconds | floats | 0.0531 | 0.0484 | rust | 11.4 |
| 160 | 1.10x | README.md: Threads | utree | 0.181 | 0.165 | Rust | ? |
| 161 | 1.10x | bench/parallel/README.md: Compiled languages: Run time at 28 threads, seconds | utree 22 | 0.181 | 0.165 | Rust | 10 |
| 162 | 1.10x | bench/parallel/README.md: Per workload: run time by threads | 28 threads | 0.181 | 0.165 | Rust | 10-50 |
| 163 | 1.10x | bench/modules/README.md: math: Compiled: run time, seconds | explog | 0.0892 | 0.0814 | rust | 12.7 |
| 164 | 1.10x | bench/modules/README.md: crypto: Compiled: run time, seconds | password | 1.26 | 1.15 | rust | 11 |
| 165 | 1.09x | README.md: Benchmark index: Real shaders | rcas | 692 | 632 | slang | 10 |
| 166 | 1.09x | bench/parallel/README.md: Per workload: run time by threads | 4 threads | 4.42 | 4.05 | Rust | 10-50 |
| 167 | 1.09x | bench/modules/README.md: http: Server, compiled: latency under load, ms | hello p50 | 0.49 | 0.45 | Zig | 11 |
| 168 | 1.08x | bench/modules/README.md: postgres: Interpreters: run time, seconds | lookup | 0.41 (fledge interp) | 0.379 | php | 12 |
| 169 | 1.08x | bench/threads/README.md: Run time, seconds | psum | 0.187 | 0.173 | rust rayon | 34.7 |
| 170 | 1.08x | bench/modules/README.md: audio: run time, seconds | mix, 48000 | 0.41 | 0.38 | rust | 20.6 |
| 171 | 1.08x | bench/modules/README.md: collections: Compiled: run time, seconds | heap | 0.124 | 0.115 | Swift | 12.9 |
| 172 | 1.08x | bench/parallel/README.md: Scripting languages: Speedup, 28 threads over 1 thread (higher is better) | wcount 5_000_000 | 1.3 (Fledge interp) | 1.4 | Bun | 11 |
| 173 | 1.07x | README.md: Benchmark index: Real shaders | bloom_up | 22.5 | 21 | original | 10 |
| 174 | 1.07x | bench/shaders/real/README.md: Results: compile time, ms | bloom_up | 22.5 | 21 | original | 10 |
| 175 | 1.07x | bench/embed/README.md: Embedded interpreters: game-script work | script → host, 5M calls (fledge_value host function) | 93.9 (Fledge interp) | 87.8 | Lua 5.5 | 11-21 |
| 176 | 1.07x | bench/parallel/README.md: Per workload: run time by threads | 16 threads | 0.201 | 0.188 | Zig | 10-50 |
| 177 | 1.07x | bench/modules/README.md: http: Server, compiled: requests per second | hello | 131364 | 140097 | Zig | 11 |
| 178 | 1.07x | README.md: Benchmark index: Real shaders | bloom_down | 17.8 | 16.7 | original | 10 |
| 179 | 1.07x | bench/shaders/real/README.md: Results: compile time, ms | bloom_down | 17.8 | 16.7 | original | 10 |
| 180 | 1.06x | bench/modules/README.md: postgres: Interpreters: run time, seconds | insert | 0.405 (fledge interp) | 0.381 | php | 12 |
| 181 | 1.06x | README.md: Benchmark index: Real shaders | scan 16M | 0.204 | 0.192 | original | 10 |
| 182 | 1.06x | bench/shaders/real/README.md: Results: GPU time, ms | scan 16M | 0.204 | 0.192 | original | 10 |
| 183 | 1.06x | bench/parallel/README.md: Scripting languages: Run time at 1 thread, seconds | mandelbrot 1000 | 0.0594 (Fledge run) | 0.056 | Bun | 11 |
| 184 | 1.06x | bench/parallel/README.md: Per workload: run time by threads | 1 thread | 0.0594 (Fledge run) | 0.056 | Bun | 11-38 |
| 185 | 1.06x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | n-body, 5M steps | 1.23 | 1.16 | C | 14 |
| 186 | 1.06x | README.md: Benchmark index: Real shaders | gltf_pbr | 1774 | 1676 | slang | 10 |
| 187 | 1.06x | bench/modules/README.md: zip: Compiled: run time, seconds | archive | 0.113 | 0.107 | c | 16 |
| 188 | 1.05x | bench/modules/README.md: vector: run time, seconds | transform, 1000k x 100 | 0.1 | 0.0953 | c | 15.1 |
| 189 | 1.05x | bench/modules/README.md: c, compiled: time per call, nanoseconds (the loop included) | text | 5.64 | 5.38 | c | 9.1 |
| 190 | 1.05x | bench/modules/README.md: c, compiled: run time, seconds | text, 50M calls | 0.282 | 0.269 | c | 9.1 |
| 191 | 1.05x | README.md: Benchmark index: Real shaders | tonemap | 1005 | 959 | slang | 10 |
| 192 | 1.05x | bench/parallel/README.md: Scripting languages: Speedup, 28 threads over 1 thread (higher is better) | psum 1_000_000 | 16.7 (Fledge interp) | 17.5 | Bun | 11 |
| 193 | 1.05x | README.md: Fledge vs Zero: 25 mistakes in both | found by the compiler | 21 | 22 | Zero | 24-34 |
| 194 | 1.05x | bench/modules/README.md: regex: Interpreters: run time, seconds (fledge run includes compiling to machine code) | ignorecase | 0.0485 (fledge run) | 0.0463 | bun | 14.9 |
| 195 | 1.05x | bench/parallel/README.md: Compiled languages: Speedup, 28 threads over 1 thread (higher is better) | fannkuchredux 12 | 19 | 19.9 | C# | 10 |
| 196 | 1.05x | README.md: GPU time, ms | reduce | 0.159 | 0.152 | glsl | ? |
| 197 | 1.05x | bench/shaders/README.md: GPU time, ms | reduce | 0.159 | 0.152 | glsl | 10.7 |
| 198 | 1.04x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | pipeline | 21.1 | 20.2 | C | 14 |
| 199 | 1.04x | README.md: Benchmark index: Real shaders | cas | 669 | 641 | slang | 10 |
| 200 | 1.04x | bench/modules/README.md: sqlite: Compiled: run time, seconds | lookup | 0.433 | 0.415 | rust | 11 |
| 201 | 1.04x | README.md: Benchmark index: Real shaders | easu | 2280 | 2187 | rust-gpu | 10 |
| 202 | 1.04x | bench/modules/README.md: encoding: Compiled: run time, seconds | numbers | 0.0172 | 0.0165 | rust | 13.8 |
| 203 | 1.04x | bench/modules/README.md: http: Server, interpreters: latency under load, ms | hello p50 | 0.5 (fledge run) | 0.48 | php | 11 |
| 204 | 1.04x | bench/modules/README.md: audio: run time, seconds | tones, 1000 | 0.158 | 0.152 | rust | 20.6 |
| 205 | 1.04x | bench/shaders/real/README.md: Results: GPU time, ms | shadow 1080p | 0.265 | 0.255 | slang | 10 |
| 206 | 1.04x | bench/modules/README.md: crypto: Interpreters: run time, seconds | password | 1.34 (fledge interp) | 1.29 | php | 11 |
| 207 | 1.04x | README.md: Benchmark index: Real shaders | shadow | 523 | 504 | slang | 10 |
| 208 | 1.04x | README.md: GPU time, ms | mandel | 0.343 | 0.331 | slang via SPIR-V | ? |
| 209 | 1.04x | bench/shaders/README.md: GPU time, ms | mandel | 0.343 | 0.331 | slang via SPIR-V | 10.7 |
| 210 | 1.03x | README.md: Benchmark index: Real shaders | shadow 4K | 0.802 | 0.775 | slang via SPIR-V | 10 |
| 211 | 1.03x | bench/shaders/real/README.md: Results: GPU time, ms | shadow 4K | 0.802 | 0.775 | slang via SPIR-V | 10 |
| 212 | 1.03x | README.md: Run time, Apple M3 Ultra | n-body, 5M steps | 0.123 | 0.119 | ASM ARM opt | 14 |
| 213 | 1.03x | bench/modules/README.md: http: Server, interpreters: requests per second | hello | 129855 (fledge run) | 134219 | php | 11 |
| 214 | 1.03x | bench/modules/README.md: collections: Interpreters: run time, seconds (fledge run includes compiling to machine code) | set | 0.0873 (fledge run) | 0.0845 | luajit | 12.9 |
| 215 | 1.03x | README.md: Benchmarks: Against C#, Java, Kotlin, Go, Swift and Zig | sieve, 50M | 0.157 | 0.152 | Go | 14 |
| 216 | 1.03x | bench/parallel/README.md: Compiled languages: Speedup, 28 threads over 1 thread (higher is better) | psum 20_000_000 | 18.5 | 19.1 | Swift | 10 |

## Peak memory (150 rows)

| # | gap | table | row | Fledge | best | best is | load |
|---:|---:|---|---|---:|---:|---|---:|
| 1 | 180.88x | bench/modules/README.md: csv: Compiled: peak memory, MB | stream | 307.5 | 1.7 | rust | 14.5 |
| 2 | 78.59x | bench/modules/README.md: postgres: Compiled: peak memory, MB | lookup | 323 | 4.11 | rust | 12 |
| 3 | 67.85x | bench/modules/README.md: time: Compiled: peak memory, MB | parse | 88.2 | 1.3 | c | 14.6 |
| 4 | 58.55x | bench/parallel/README.md: Compiled languages: Peak memory at 28 threads, MB | mandelbrot | 64.4 | 1.1 | C | 10 |
| 5 | 32.08x | bench/modules/README.md: sqlite: Compiled: peak memory, MB | query | 137 | 4.27 | c | 11 |
| 6 | 29.13x | bench/modules/README.md: csv: Interpreters: peak memory, MB | stream | 317.5 (fledge run) | 10.9 | python | 14.5 |
| 7 | 27.60x | bench/modules/README.md: http: Client, compiled: download throughput, MB/s | peak memory, MB | 138 | 5 | c | 11 |
| 8 | 25.60x | bench/modules/README.md: cli: Compiled: peak memory, MB | parse | 89.6 | 3.5 | rust | 8.6 |
| 9 | 18.04x | bench/modules/README.md: config: Compiled: peak memory, MB | env | 653.2 | 36.2 | rust | 9.4 |
| 10 | 17.47x | bench/modules/README.md: cli: Compiled: peak memory, MB | help | 55.9 | 3.2 | rust | 8.6 |
| 11 | 11.63x | bench/modules/README.md: sqlite: Interpreters: peak memory, MB | query | 143 (fledge interp) | 12.3 | python | 11 |
| 12 | 8.27x | bench/modules/README.md: llm: Compiled: peak memory, MB | stream, 200,000 pieces | 105.9 | 12.8 | rust | 15 |
| 13 | 6.96x | bench/modules/README.md: cli: Interpreters: peak memory, MB | parse | 97.4 (fledge interp) | 14 | python | 8.6 |
| 14 | 6.85x | bench/modules/README.md: sqlite: Compiled: peak memory, MB | insert | 30.5 | 4.45 | c | 11 |
| 15 | 6.55x | bench/modules/README.md: time: Interpreters: peak memory, MB | parse | 92.3 (fledge interp) | 14.1 | python | 14.6 |
| 16 | 6.47x | bench/parallel/README.md: Scripting languages: Peak memory at 28 threads, MB | spectralnorm | 9.7 (Fledge interp) | 1.5 | Lua | 11 |
| 17 | 6.13x | bench/parallel/README.md: Scripting languages: Peak memory at 28 threads, MB | fannkuchredux | 9.2 (Fledge interp) | 1.5 | Lua | 11 |
| 18 | 5.74x | bench/modules/README.md: time: Interpreters: peak memory, MB | format | 10.9 (fledge run) | 1.9 | luajit | 14.6 |
| 19 | 5.63x | bench/modules/README.md: llm: Compiled: peak memory, MB | 2,000 requests | 19.7 | 3.5 | rust | 15 |
| 20 | 5.36x | bench/parallel/README.md: Compiled languages: Peak memory at 28 threads, MB | ptree | 154.9 | 28.9 | Rust | 10 |
| 21 | 5.15x | bench/modules/README.md: sqlite: Compiled: peak memory, MB | lookup | 21.9 | 4.25 | c | 11 |
| 22 | 5.12x | bench/modules/README.md: csv: Compiled: peak memory, MB | write | 158.8 | 31 | rust | 14.5 |
| 23 | 4.92x | bench/threads/README.md: Peak memory, MB | ptree | 139.2 | 28.3 | rust std::thread | 34.7 |
| 24 | 4.88x | bench/modules/README.md: zip: Compiled: peak memory, MB | archive | 60 | 12.3 | c | 16 |
| 25 | 4.71x | bench/modules/README.md: unicode: Compiled: peak memory, MB | count | 82.4 | 17.5 | rust | 15.6 |
| 26 | 4.58x | bench/modules/README.md: fs: Compiled: peak memory, MB | walk | 5.5 | 1.2 | c | 17.1 |
| 27 | 4.40x | README.md: Peak memory, Apple M3 Ultra | words | 110 | 25 | C | 14 |
| 28 | 4.16x | bench/modules/README.md: mail: Compiled: peak memory, MB | 200 messages | 7.9 | 1.9 | rust | 12 |
| 29 | 4.12x | bench/modules/README.md: cli: Interpreters: peak memory, MB | help | 67.1 (fledge run) | 16.3 | ruby | 8.6 |
| 30 | 4.00x | bench/parallel/README.md: Scripting languages: Peak memory at 28 threads, MB | mandelbrot | 10 (Fledge interp) | 2.5 | Lua | 11 |
| 31 | 3.99x | bench/modules/README.md: csv: Interpreters: peak memory, MB | write | 182.2 (fledge run) | 45.7 | ruby | 14.5 |
| 32 | 3.86x | bench/modules/README.md: mail: Compiled: peak memory, MB | 2,000 messages | 8.5 | 2.2 | rust | 12 |
| 33 | 3.82x | bench/modules/README.md: postgres: Compiled: peak memory, MB | query | 46.2 | 12.1 | c | 12 |
| 34 | 3.58x | bench/modules/README.md: llm: Interpreters: peak memory, MB | stream, 200,000 pieces | 112.4 (fledge interp) | 31.4 | python | 15 |
| 35 | 3.57x | bench/modules/README.md: math: Interpreters: peak memory, MB | explog | 5 (fledge interp) | 1.4 | lua | 12.7 |
| 36 | 3.50x | bench/modules/README.md: math: Interpreters: peak memory, MB | trig | 4.9 (fledge interp) | 1.4 | lua | 12.7 |
| 37 | 3.47x | bench/modules/README.md: random: Interpreters: peak memory, MB | ints | 5.2 (fledge interp) | 1.5 | lua | 11.4 |
| 38 | 3.45x | README.md: Peak memory, Apple M3 Ultra | sort | 83.2 | 24.1 | C | 14 |
| 39 | 3.44x | bench/modules/README.md: terminal, interpreters: peak memory, MB | progress | 5.5 (fledge interp) | 1.6 | luajit | 22.4 |
| 40 | 3.34x | bench/modules/README.md: collections: Interpreters: peak memory, MB | counter | 12.7 (fledge interp) | 3.8 | luajit | 12.9 |
| 41 | 3.27x | bench/modules/README.md: zip: Compiled: peak memory, MB | decompress | 122 | 37.3 | c | 16 |
| 42 | 3.24x | bench/modules/README.md: terminal, interpreters: peak memory, MB | style | 5.5 (fledge interp) | 1.7 | luajit | 22.4 |
| 43 | 3.05x | README.md: Peak memory, run from source | nbody | 4.52 (Fledge interp) | 1.48 | Lua 5.5 | 8 |
| 44 | 2.99x | bench/modules/README.md: sqlite: Interpreters: peak memory, MB | insert | 37.7 (fledge interp) | 12.6 | python | 11 |
| 45 | 2.96x | README.md: Peak memory, run from source | hello world | 4.12 (Fledge interp) | 1.39 | LuaJIT | 8 |
| 46 | 2.96x | bench/parallel/README.md: Compiled languages: Peak memory at 28 threads, MB | psort | 575.1 | 194.1 | Rust | 10 |
| 47 | 2.94x | bench/modules/README.md: c, interpreters: peak memory, MB | add | 5 (fledge interp) | 1.7 | luajit | 9.1 |
| 48 | 2.93x | bench/modules/README.md: random: Interpreters: peak memory, MB | floats | 4.4 (fledge interp) | 1.5 | lua | 11.4 |
| 49 | 2.92x | bench/modules/README.md: log: Interpreters: peak memory, MB | jsonl | 44.6 (fledge interp) | 15.3 | python | 11.7 |
| 50 | 2.88x | bench/modules/README.md: c, interpreters: peak memory, MB | text | 4.9 (fledge interp) | 1.7 | luajit | 9.1 |
| 51 | 2.87x | README.md: Peak memory, run from source | fib | 4.22 (Fledge interp) | 1.47 | Lua 5.5 | 8 |
| 52 | 2.87x | README.md: Peak memory, run from source | collatz | 4.22 (Fledge interp) | 1.47 | Lua 5.5 | 8 |
| 53 | 2.78x | bench/flagship/README.md: logscope peak memory | 1 thread | 1983 | 713 | Rust | 26 |
| 54 | 2.75x | bench/embed/README.md: Peak memory of the host process | script → host, 5M calls (fledge_value host function) | 4.4 (Fledge interp) | 1.6 | Lua 5.5 | 11-21 |
| 55 | 2.75x | bench/embed/README.md: Peak memory of the host process | script → host, 5M calls (C function: fledge_extern / lua_CFunction) | 4.4 (Fledge interp) | 1.6 | Lua 5.5 | 11-21 |
| 56 | 2.75x | bench/embed/README.md: Peak memory of the host process | host → script, 1M calls | 4.4 (Fledge interp) | 1.6 | Lua 5.5 | 11-21 |
| 57 | 2.75x | bench/embed/README.md: Peak memory of the host process | 10k entities × 100 ticks through host functions | 4.4 (Fledge interp) | 1.6 | Lua 5.5 | 11-21 |
| 58 | 2.69x | README.md: Peak memory, Apple M3 Ultra | text | 105 | 39 | C | 14 |
| 59 | 2.69x | bench/modules/README.md: json: Compiled: peak memory, MB | parse | 68.6 | 25.5 | C# AOT | 26.8 |
| 60 | 2.69x | bench/embed/README.md: Peak memory of the host process | start and load the script | 4.3 (Fledge interp) | 1.6 | Lua 5.5, LuaJIT | 11-21 |
| 61 | 2.67x | bench/parallel/README.md: Compiled languages: Peak memory at 28 threads, MB | spectralnorm | 4.8 | 1.8 | C++ | 10 |
| 62 | 2.63x | bench/modules/README.md: log: Compiled: peak memory, MB | text | 20 | 7.6 | rust | 11.7 |
| 63 | 2.56x | bench/modules/README.md: collections: Compiled: peak memory, MB | sorted_map | 21.8 | 8.5 | rust | 12.9 |
| 64 | 2.56x | bench/modules/README.md: collections: Compiled: peak memory, MB | deque | 65.2 | 25.5 | c++ | 12.9 |
| 65 | 2.54x | bench/modules/README.md: log: Compiled: peak memory, MB | jsonl | 39.9 | 15.7 | rust | 11.7 |
| 66 | 2.51x | bench/flagship/README.md: logscope peak memory | all cores | 2000 | 797 | Rust | 26 |
| 67 | 2.46x | bench/modules/README.md: crypto: Compiled: peak memory, MB | encrypt | 166 | 67.4 | c | 11 |
| 68 | 2.46x | bench/modules/README.md: audio: peak memory, MB | tones | 3.2 | 1.3 | c | 20.6 |
| 69 | 2.44x | bench/embed/README.md: Peak memory of the host process | 64×64 diffusion field × 200 ticks | 4.4 (Fledge interp) | 1.8 | Lua 5.5 | 11-21 |
| 70 | 2.42x | bench/embed/README.md: Peak memory of the host process | 1M string events (dispatch on the name, some text building) | 4.6 (Fledge interp) | 1.9 | Lua 5.5, LuaJIT | 11-21 |
| 71 | 2.27x | bench/modules/README.md: fs: Compiled: peak memory, MB | copy | 6.8 | 3 | rust | 17.1 |
| 72 | 2.27x | bench/modules/README.md: json: Compiled: peak memory, MB | write | 77.5 | 34.2 | rust | 26.8 |
| 73 | 2.21x | bench/modules/README.md: unicode: Interpreters: peak memory, MB | count | 86 (fledge interp) | 38.9 | php | 15.6 |
| 74 | 2.11x | bench/modules/README.md: regex: Compiled: peak memory, MB | ips | 206.9 | 98 | c | 14.9 |
| 75 | 2.10x | bench/modules/README.md: zip: Compiled: peak memory, MB | compress | 146 | 69.5 | c | 16 |
| 76 | 2.08x | bench/modules/README.md: sqlite: Interpreters: peak memory, MB | lookup | 26 (fledge interp) | 12.5 | python | 11 |
| 77 | 2.07x | bench/modules/README.md: process: Interpreters: peak memory, MB | spawn | 5.8 (fledge interp) | 2.8 | lua, luajit | 10.1 |
| 78 | 2.05x | bench/modules/README.md: vector: peak memory, MB | particles | 11.9 | 5.8 | c | 15.1 |
| 79 | 2.03x | bench/modules/README.md: collections: Compiled: peak memory, MB | counter | 7.7 | 3.8 | Zig | 12.9 |
| 80 | 2.01x | bench/modules/README.md: regex: Interpreters: peak memory, MB | ips | 211.1 (fledge interp) | 105 | lua | 14.9 |
| 81 | 1.99x | bench/modules/README.md: zip: Interpreters: peak memory, MB | decompress | 126 (fledge interp) | 63.4 | ruby | 16 |
| 82 | 1.98x | bench/modules/README.md: encoding: Compiled: peak memory, MB | numbers | 92.8 | 46.9 | c | 13.8 |
| 83 | 1.98x | bench/modules/README.md: crypto: Compiled: peak memory, MB | hash | 129 | 65.3 | c | 11 |
| 84 | 1.93x | bench/parallel/README.md: Compiled languages: Peak memory at 28 threads, MB | fannkuchredux | 2.9 | 1.5 | Swift | 10 |
| 85 | 1.90x | bench/modules/README.md: postgres: Compiled: peak memory, MB | insert | 7.62 | 4.02 | c | 12 |
| 86 | 1.88x | bench/modules/README.md: unicode: Compiled: peak memory, MB | nfc | 67.8 | 36 | rust | 15.6 |
| 87 | 1.80x | bench/modules/README.md: image, interpreters: peak memory, MB | resize | 151.6 (fledge interp) | 84.3 | php | 16.4 |
| 88 | 1.80x | bench/modules/README.md: image: peak memory, MB | png-read | 167 | 93 | rust image | 19.0 |
| 89 | 1.78x | bench/parallel/README.md: Compiled languages: Peak memory at 28 threads, MB | pipe | 3.2 | 1.8 | C | 10 |
| 90 | 1.77x | bench/modules/README.md: crypto: Interpreters: peak memory, MB | encrypt | 161 (fledge run) | 91.2 | php | 11 |
| 91 | 1.76x | bench/parallel/README.md: Scripting languages: Peak memory at 28 threads, MB | pmap | 46.7 (Fledge interp) | 26.6 | PHP | 11 |
| 92 | 1.74x | bench/modules/README.md: encoding: Compiled: peak memory, MB | hex | 225.3 | 129.2 | c | 13.8 |
| 93 | 1.74x | bench/modules/README.md: image: peak memory, MB | jpeg-write | 120 | 69 | c stb | 19.0 |
| 94 | 1.74x | bench/parallel/README.md: Scripting languages: Peak memory at 28 threads, MB | ptree | 42.9 (Fledge run) | 24.7 | Python | 11 |
| 95 | 1.73x | bench/modules/README.md: crypto: Interpreters: peak memory, MB | hash | 133 (fledge interp) | 76.7 | python | 11 |
| 96 | 1.72x | bench/modules/README.md: image: peak memory, MB | jpeg-read | 110 | 64 | c stb | 19.0 |
| 97 | 1.69x | bench/modules/README.md: encoding: Compiled: peak memory, MB | base64 | 182.7 | 107.9 | c | 13.8 |
| 98 | 1.69x | bench/modules/README.md: regex: Compiled: peak memory, MB | replace | 318.1 | 188.3 | c | 14.9 |
| 99 | 1.68x | bench/modules/README.md: regex: Interpreters: peak memory, MB | replace | 322.2 (fledge interp) | 191.3 | lua | 14.9 |
| 100 | 1.68x | README.md: Peak memory, run from source | words | 115 (Fledge run) | 68.4 | LuaJIT | 8 |
| 101 | 1.66x | bench/modules/README.md: unicode: Interpreters: peak memory, MB | case | 90.3 (fledge run) | 54.3 | php | 15.6 |
| 102 | 1.66x | bench/modules/README.md: encoding: Interpreters: peak memory, MB | hex | 229.2 (fledge interp) | 138.1 | python | 13.8 |
| 103 | 1.65x | bench/modules/README.md: image, interpreters: peak memory, MB | jpeg-read | 114.3 (fledge interp) | 69.4 | php | 16.4 |
| 104 | 1.65x | bench/modules/README.md: unicode: Compiled: peak memory, MB | case | 81.5 | 49.5 | rust | 15.6 |
| 105 | 1.64x | bench/modules/README.md: config: Interpreters: peak memory, MB | toml | 72.5 (fledge interp) | 44.2 | python | 9.4 |
| 106 | 1.62x | bench/modules/README.md: log: Interpreters: peak memory, MB | text | 24.8 (fledge interp) | 15.3 | python | 11.7 |
| 107 | 1.60x | bench/modules/README.md: encoding: Interpreters: peak memory, MB | numbers | 97.4 (fledge interp) | 60.9 | ruby | 13.8 |
| 108 | 1.59x | bench/modules/README.md: image, interpreters: peak memory, MB | png-read | 170.8 (fledge interp) | 107.1 | python | 16.4 |
| 109 | 1.59x | bench/modules/README.md: encoding: Interpreters: peak memory, MB | base64 | 186.5 (fledge interp) | 117.1 | python | 13.8 |
| 110 | 1.57x | bench/modules/README.md: http: Client, interpreters: download throughput, MB/s | peak memory, MB | 141 (fledge interp) | 90 | php | 11 |
| 111 | 1.50x | bench/modules/README.md: collections: Compiled: peak memory, MB | set | 17.2 | 11.5 | rust | 12.9 |
| 112 | 1.49x | bench/modules/README.md: zip: Interpreters: peak memory, MB | archive | 71.2 (fledge run) | 47.7 | python | 16 |
| 113 | 1.47x | bench/modules/README.md: postgres: Interpreters: peak memory, MB | query | 53.1 (fledge interp) | 36.1 | php | 12 |
| 114 | 1.47x | bench/modules/README.md: image, interpreters: peak memory, MB | jpeg-write | 123.7 (fledge interp) | 84.3 | php | 16.4 |
| 115 | 1.46x | bench/modules/README.md: zip: Interpreters: peak memory, MB | compress | 150 (fledge interp) | 103 | ruby | 16 |
| 116 | 1.42x | bench/modules/README.md: llm: Interpreters: peak memory, MB | 2,000 requests | 27.8 (fledge interp) | 19.6 | python | 15 |
| 117 | 1.39x | bench/modules/README.md: http: Client, interpreters: download throughput, MB/s | 10 x 64 MB | 3962 (fledge interp) | 5508 | bun | 11 |
| 118 | 1.39x | bench/modules/README.md: collections: Interpreters: peak memory, MB | set | 21.9 (fledge interp) | 15.8 | luajit | 12.9 |
| 119 | 1.36x | bench/modules/README.md: image, interpreters: peak memory, MB | png-write | 158.8 (fledge interp) | 116.7 | python | 16.4 |
| 120 | 1.36x | bench/modules/README.md: unicode: Interpreters: peak memory, MB | nfc | 71.5 (fledge interp) | 52.7 | ruby | 15.6 |
| 121 | 1.34x | bench/modules/README.md: window: peak memory, MB | shapes | 6.3 | 4.7 | c | 31.4 |
| 122 | 1.33x | bench/modules/README.md: regex: Compiled: peak memory, MB | captures | 130.1 | 98 | c | 14.9 |
| 123 | 1.29x | bench/parallel/README.md: Compiled languages: Peak memory at 28 threads, MB | utree | 4 | 3.1 | Rust | 10 |
| 124 | 1.28x | bench/modules/README.md: regex: Interpreters: peak memory, MB | captures | 134.2 (fledge interp) | 105 | lua | 14.9 |
| 125 | 1.27x | bench/modules/README.md: json: Compiled: peak memory, MB | read | 33.4 | 26.3 | rust | 26.8 |
| 126 | 1.27x | bench/modules/README.md: collections: Compiled: peak memory, MB | lru | 6.2 | 4.9 | Zig | 12.9 |
| 127 | 1.23x | bench/modules/README.md: image: peak memory, MB | png-write | 155 | 126 | rust image | 19.0 |
| 128 | 1.23x | bench/modules/README.md: process: Interpreters: peak memory, MB | capture | 60.4 (fledge interp) | 49.3 | php | 10.1 |
| 129 | 1.21x | bench/modules/README.md: regex: Compiled: peak memory, MB | ignorecase | 119 | 98 | c | 14.9 |
| 130 | 1.20x | bench/modules/README.md: http: Client, compiled: download throughput, MB/s | 10 x 64 MB | 3881 | 4662 | C# AOT | 11 |
| 131 | 1.19x | bench/modules/README.md: json: Interpreters: peak memory, MB | parse | 73.3 (fledge interp) | 61.6 | bun | 26.8 |
| 132 | 1.19x | bench/modules/README.md: collections: Compiled: peak memory, MB | heap | 6.3 | 5.3 | rust | 12.9 |
| 133 | 1.18x | bench/modules/README.md: websocket: Compiled: peak memory, MB | 2,000 round trips of 100 KB | 6.5 | 5.5 | rust | 15 |
| 134 | 1.17x | bench/modules/README.md: vector: peak memory, MB | transform | 14.8 | 12.6 | c | 15.1 |
| 135 | 1.15x | bench/modules/README.md: window: peak memory, MB | sprites | 5.4 | 4.7 | c | 31.4 |
| 136 | 1.09x | bench/modules/README.md: c, compiled: peak memory, MB | add | 1.2 | 1.1 | c | 9.1 |
| 137 | 1.09x | bench/modules/README.md: c, compiled: peak memory, MB | text | 1.2 | 1.1 | c | 9.1 |
| 138 | 1.09x | bench/modules/README.md: random: Compiled: peak memory, MB | floats | 1.2 | 1.1 | c | 11.4 |
| 139 | 1.09x | bench/modules/README.md: random: Compiled: peak memory, MB | ints | 1.2 | 1.1 | c | 11.4 |
| 140 | 1.09x | bench/modules/README.md: terminal: peak memory, MB | style | 1.2 | 1.1 | c | 13.5 |
| 141 | 1.09x | bench/modules/README.md: terminal: peak memory, MB | progress | 1.2 | 1.1 | c | 13.5 |
| 142 | 1.08x | bench/modules/README.md: points (value structs): Compiled: peak memory, MB | points | 34.3 | 31.7 | c, c++ | 31.8 |
| 143 | 1.08x | README.md: Peak memory, Apple M3 Ultra | n-body, 5M steps | 1.23 | 1.14 | ASM ARM | 14 |
| 144 | 1.07x | bench/modules/README.md: crypto: Compiled: peak memory, MB | sign | 1.47 | 1.38 | c | 11 |
| 145 | 1.06x | README.md: Peak memory, Apple M3 Ultra | fib(42) | 1.19 | 1.12 | ASM ARM | 14 |
| 146 | 1.06x | bench/modules/README.md: config: Interpreters: peak memory, MB | env | 43.6 (fledge interp) | 41.3 | luajit | 9.4 |
| 147 | 1.04x | README.md: Peak memory, Apple M3 Ultra | pipeline | 21.1 | 20.2 | C | 14 |
| 148 | 1.04x | README.md: Peak memory, Apple M3 Ultra | collatz, 5M | 1.19 | 1.14 | Zero | 14 |
| 149 | 1.04x | bench/modules/README.md: regex: Interpreters: peak memory, MB | ignorecase | 123.1 (fledge interp) | 118.3 | ruby | 14.9 |
| 150 | 1.03x | README.md: Peak memory, Apple M3 Ultra | trees | 9.23 | 8.95 | Rust | 14 |

## Size of the program or source (117 rows)

| # | gap | table | row | Fledge | best | best is | load |
|---:|---:|---|---|---:|---:|---|---:|
| 1 | 108.00x | bench/modules/README.md: json: Compiled: size of the program, KB | parse | 108 | 1 | Java | 26.8 |
| 2 | 106.00x | bench/modules/README.md: regex: Compiled: size of the program, KB | replace | 106 | 1 | Java | 14.9 |
| 3 | 105.00x | bench/modules/README.md: regex: Compiled: size of the program, KB | captures | 105 | 1 | Java | 14.9 |
| 4 | 105.00x | bench/modules/README.md: regex: Compiled: size of the program, KB | ignorecase | 105 | 1 | Java | 14.9 |
| 5 | 105.00x | bench/modules/README.md: regex: Compiled: size of the program, KB | ips | 105 | 1 | Java | 14.9 |
| 6 | 87.00x | bench/modules/README.md: collections: Compiled: size of the program, KB | counter | 87 | 1 | Java | 12.9 |
| 7 | 78.33x | bench/modules/README.md: http: Server, compiled: size | binary, KB | 235 | 3 | Java | 11 |
| 8 | 52.00x | bench/modules/README.md: collections: Compiled: size of the program, KB | deque | 52 | 1 | Java | 12.9 |
| 9 | 52.00x | bench/modules/README.md: collections: Compiled: size of the program, KB | heap | 52 | 1 | Java | 12.9 |
| 10 | 52.00x | bench/modules/README.md: collections: Compiled: size of the program, KB | set | 52 | 1 | Java | 12.9 |
| 11 | 49.33x | bench/modules/README.md: json: Compiled: size of the program, KB | write | 148 | 3 | Java | 26.8 |
| 12 | 45.50x | bench/modules/README.md: sqlite: Compiled: size of the program, KB | insert | 91 | 2 | Java | 11 |
| 13 | 44.50x | bench/modules/README.md: sqlite: Compiled: size of the program, KB | query | 89 | 2 | Java | 11 |
| 14 | 36.50x | bench/modules/README.md: sqlite: Compiled: size of the program, KB | lookup | 73 | 2 | Java | 11 |
| 15 | 35.00x | bench/modules/README.md: collections: Compiled: size of the program, KB | sorted_map | 70 | 2 | Java | 12.9 |
| 16 | 32.25x | bench/modules/README.md: json: Compiled: size of the program, KB | read | 129 | 4 | Java | 26.8 |
| 17 | 26.50x | bench/modules/README.md: collections: Compiled: size of the program, KB | lru | 53 | 2 | Java | 12.9 |
| 18 | 10.49x | bench/modules/README.md: llm: Compiled: size | binary, KB | 367 | 35 | c | 15 |
| 19 | 7.06x | bench/modules/README.md: mail: Compiled: size | binary, KB | 233 | 33 | c | 12 |
| 20 | 5.54x | README.md: Fledge vs Zero 0.3.4: program size | fib(42) | 181 | 32.7 | C | 24-34 |
| 21 | 5.03x | README.md: Fledge vs Zero 0.3.4: program size | collatz, 5M | 164 | 32.6 | C | 24-34 |
| 22 | 3.24x | README.md: Build time of bench/big (minidb, 3,000 lines) | optimised build after a change in one file | 398 | 123 | C | 23 |
| 23 | 3.00x | bench/modules/README.md: zip: Interpreters: source lines | decompress | 6 | 2 | php | 16 |
| 24 | 2.73x | bench/modules/README.md: postgres: Compiled: size of the program, KB | lookup | 90 | 33 | c | 12 |
| 25 | 2.65x | bench/modules/README.md: postgres: Compiled: size of the program, KB | insert | 90 | 34 | c | 12 |
| 26 | 2.65x | bench/modules/README.md: postgres: Compiled: size of the program, KB | query | 90 | 34 | c | 12 |
| 27 | 2.33x | bench/modules/README.md: zip: Interpreters: source lines | compress | 7 | 3 | php | 16 |
| 28 | 2.20x | bench/modules/README.md: postgres: Interpreters: source lines | lookup | 11 | 5 | php | 12 |
| 29 | 2.20x | README.md: Size of the built program, Apple M3 Ultra | trees | 72 | 32.8 | C | 14 |
| 30 | 2.15x | bench/modules/README.md: terminal: size of the program, KB | term | 71 | 33 | c | 13.5 |
| 31 | 2.15x | bench/modules/README.md: zip: Compiled: size of the program, KB | decompress | 71 | 33 | c | 16 |
| 32 | 2.13x | README.md: Size of the built program, Apple M3 Ultra | sort | 70 | 32.9 | C | 14 |
| 33 | 2.12x | bench/modules/README.md: encoding: Compiled: size of the program, KB | base64 | 70 | 33 | c | 13.8 |
| 34 | 2.12x | bench/modules/README.md: encoding: Compiled: size of the program, KB | hex | 70 | 33 | c | 13.8 |
| 35 | 2.12x | bench/modules/README.md: time: Compiled: size of the program, KB | parse | 70 | 33 | c | 14.6 |
| 36 | 2.12x | bench/modules/README.md: window: size of the program, KB | draw | 70 | 33 | c | 31.4 |
| 37 | 2.12x | bench/modules/README.md: fs: Compiled: size of the program, KB | walk | 70 | 33 | c | 17.1 |
| 38 | 2.12x | bench/modules/README.md: zip: Compiled: size of the program, KB | archive | 72 | 34 | c | 16 |
| 39 | 2.10x | README.md: Size of the built program, Apple M3 Ultra | text | 69 | 32.9 | C | 14 |
| 40 | 2.09x | README.md: Size of the built program, Apple M3 Ultra | words | 69 | 33 | C | 14 |
| 41 | 2.09x | bench/modules/README.md: vector: size of the program, KB | vec | 69 | 33 | c | 15.1 |
| 42 | 2.09x | README.md: Build time of bench/big (minidb, 3,000 lines) | optimised build | 418 | 200 | C | 23 |
| 43 | 2.09x | bench/modules/README.md: zip: Compiled: size of the program, KB | compress | 71 | 34 | c | 16 |
| 44 | 2.00x | bench/modules/README.md: crypto: Interpreters: source lines | hash | 12 | 6 | php | 11 |
| 45 | 1.83x | bench/modules/README.md: sqlite: Interpreters: source lines | lookup | 11 | 6 | python, node | 11 |
| 46 | 1.71x | bench/modules/README.md: crypto: Interpreters: source lines | password | 12 | 7 | php | 11 |
| 47 | 1.70x | bench/parallel/README.md: Compiled languages: Size of the source, tokens | fannkuchredux | 657 | 387 | Swift | 10 |
| 48 | 1.65x | bench/generics/README.md: Run time of generic code, seconds | binary search, `T: ord`, 2M calls on [long] and [f64] | 0.209 | 0.127 | C++ | 9 |
| 49 | 1.64x | bench/modules/README.md: crypto: Compiled: size of the program, KB | hash | 54 | 33 | c | 11 |
| 50 | 1.62x | bench/modules/README.md: postgres: Interpreters: source lines | insert | 13 | 8 | php | 12 |
| 51 | 1.62x | README.md: Size of the built program, Apple M3 Ultra | pipeline | 53 | 32.7 | C | 14 |
| 52 | 1.61x | bench/modules/README.md: audio: size of the program, KB | snd | 53 | 33 | c | 20.6 |
| 53 | 1.61x | bench/modules/README.md: crypto: Compiled: size of the program, KB | password | 53 | 33 | c | 11 |
| 54 | 1.61x | bench/modules/README.md: crypto: Compiled: size of the program, KB | sign | 53 | 33 | c | 11 |
| 55 | 1.60x | README.md: Size of the built program, Apple M3 Ultra | n-body, 5M steps | 52 | 32.6 | C | 14 |
| 56 | 1.59x | README.md: Size of the built program, Apple M3 Ultra | fib(42) | 52 | 32.7 | C, ASM ARM, ASM ARM opt | 14 |
| 57 | 1.59x | README.md: Size of the built program, Apple M3 Ultra | sieve, 50M | 52 | 32.7 | C | 14 |
| 58 | 1.59x | README.md: Size of the built program, Apple M3 Ultra | matrix multiply, 800x800 | 52 | 32.7 | C | 14 |
| 59 | 1.59x | bench/modules/README.md: crypto: Compiled: size of the program, KB | encrypt | 54 | 34 | c | 11 |
| 60 | 1.58x | bench/modules/README.md: c, compiled: size of the program, KB | calls | 52 | 33 | c | 9.1 |
| 61 | 1.58x | bench/modules/README.md: random: Compiled: size of the program, KB | shuffle | 52 | 33 | c | 11.4 |
| 62 | 1.58x | bench/modules/README.md: encoding: Compiled: size of the program, KB | numbers | 52 | 33 | c | 13.8 |
| 63 | 1.58x | bench/modules/README.md: time: Compiled: size of the program, KB | format | 52 | 33 | c | 14.6 |
| 64 | 1.56x | README.md: Size of the built program, Apple M3 Ultra | collatz, 5M | 51 | 32.7 | C, ASM ARM opt | 14 |
| 65 | 1.55x | bench/modules/README.md: math: Compiled: size of the program, KB | explog | 51 | 33 | c | 12.7 |
| 66 | 1.55x | bench/modules/README.md: math: Compiled: size of the program, KB | trig | 51 | 33 | c | 12.7 |
| 67 | 1.55x | bench/modules/README.md: random: Compiled: size of the program, KB | floats | 51 | 33 | c | 11.4 |
| 68 | 1.55x | bench/modules/README.md: random: Compiled: size of the program, KB | ints | 51 | 33 | c | 11.4 |
| 69 | 1.55x | bench/modules/README.md: time: Compiled: size of the program, KB | now | 51 | 33 | c | 14.6 |
| 70 | 1.55x | bench/modules/README.md: sqlite: Interpreters: source lines | query | 17 | 11 | php | 11 |
| 71 | 1.50x | bench/modules/README.md: sqlite: Interpreters: source lines | insert | 15 | 10 | python, node | 11 |
| 72 | 1.47x | bench/modules/README.md: image, interpreters: size of the source | lines | 22 (fledge interp) | 15 | php | 16.4 |
| 73 | 1.46x | bench/modules/README.md: c, interpreters: size of the source, lines / tokens | lines | 19 | 13 | python | 9.1 |
| 74 | 1.45x | bench/modules/README.md: crypto: Interpreters: source lines | encrypt | 16 | 11 | php | 11 |
| 75 | 1.44x | bench/modules/README.md: crypto: Interpreters: source lines | sign | 13 | 9 | node, ruby | 11 |
| 76 | 1.44x | bench/modules/README.md: window, interpreters: size of the source | lines | 36 (fledge interp) | 25 | python | 31.6 |
| 77 | 1.42x | bench/modules/README.md: postgres: Interpreters: source lines | query | 17 | 12 | php | 12 |
| 78 | 1.41x | bench/modules/README.md: sqlite: Interpreters: source tokens | lookup | 100 | 71 | python | 11 |
| 79 | 1.38x | bench/parallel/README.md: Compiled languages: Size of the source, tokens | mandelbrot | 454 | 329 | C | 10 |
| 80 | 1.35x | bench/modules/README.md: sqlite: Interpreters: source tokens | query | 127 | 94 | python | 11 |
| 81 | 1.31x | bench/modules/README.md: zip: Interpreters: source lines | archive | 17 | 13 | python, php | 16 |
| 82 | 1.31x | bench/modules/README.md: vector: size of the source | lines | 64 | 49 | rust glam | 15.1 |
| 83 | 1.29x | bench/modules/README.md: audio, interpreters: size of the source | lines | 31 (fledge interp) | 24 | python | 31.3 |
| 84 | 1.28x | bench/modules/README.md: sqlite: Interpreters: source tokens | insert | 176 | 137 | python | 11 |
| 85 | 1.24x | bench/modules/README.md: zip: Interpreters: source tokens | decompress | 47 | 38 | php | 23 |
| 86 | 1.23x | bench/modules/README.md: terminal, interpreters: size of the source | lines | 16 (fledge interp) | 13 | python, node, lua | 22.4 |
| 87 | 1.22x | bench/modules/README.md: crypto: Interpreters: source tokens | sign | 94 | 77 | ruby | 19 |
| 88 | 1.22x | bench/shaders/real/README.md: Results: source, lines | cloth | 100 | 82 | slang | 10 |
| 89 | 1.21x | bench/jobs/README.md: Size of the source: tokens | ecs | 334 | 276 | rust rayon, systems in turn | 19.8 |
| 90 | 1.18x | README.md: Size of the source in tokens | matmul | 165 | 140 | Kotlin | 14-31 |
| 91 | 1.16x | README.md: Size of the source in tokens | fib | 43 | 37 | C# | 14-31 |
| 92 | 1.15x | bench/modules/README.md: websocket: Compiled: run time, seconds | 2,000 round trips of 100 KB | 0.172 | 0.15 | rust | 15 |
| 93 | 1.14x | README.md: Size of the source in tokens | nbody | 888 | 779 | Go | 14-31 |
| 94 | 1.14x | README.md: Size of the source in tokens | trees | 193 | 170 | Kotlin | 14-31 |
| 95 | 1.12x | bench/modules/README.md: c, interpreters: size of the source, lines / tokens | tokens | 120 | 107 | ruby | 9.1 |
| 96 | 1.12x | bench/modules/README.md: c, compiled: size of the source, lines / tokens | lines | 19 | 17 | c | 9.1 |
| 97 | 1.12x | bench/parallel/README.md: Compiled languages: Size of the source, tokens | pipe | 249 | 223 | Kotlin | 10 |
| 98 | 1.11x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | bloom_down | 706 | 637 | slang | 10 |
| 99 | 1.10x | bench/modules/README.md: zip: Interpreters: source tokens | archive | 150 | 136 | python | 23 |
| 100 | 1.09x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | rcas | 692 | 632 | slang | 10 |
| 101 | 1.09x | bench/shaders/real/README.md: Results: source, lines | bloom_down | 47 | 43 | slang | 10 |
| 102 | 1.09x | bench/modules/README.md: postgres: Interpreters: source tokens | lookup | 108 | 99 | php | 20 |
| 103 | 1.09x | bench/shaders/real/README.md: Results: source, lines | tonemap | 84 | 77 | slang | 10 |
| 104 | 1.09x | bench/shaders/real/README.md: Results: source, lines | nbody | 48 | 44 | slang | 10 |
| 105 | 1.09x | bench/shaders/real/README.md: Results: source, lines | cas | 49 | 45 | slang | 10 |
| 106 | 1.08x | bench/parallel/README.md: Compiled languages: Size of the source, tokens | spectralnorm | 433 | 401 | Swift | 10 |
| 107 | 1.08x | bench/modules/README.md: crypto: Interpreters: source tokens | hash | 70 | 65 | python | 19 |
| 108 | 1.07x | bench/shaders/real/README.md: Results: source, lines | easu | 138 | 129 | slang | 10 |
| 109 | 1.06x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | gltf_pbr | 1774 | 1676 | slang | 10 |
| 110 | 1.05x | bench/parallel/README.md: Compiled languages: Size of the source, tokens | wcount | 500 | 475 | Kotlin | 10 |
| 111 | 1.05x | bench/parallel/README.md: Compiled languages: Size of the source, tokens | psum | 126 | 120 | Java | 10 |
| 112 | 1.05x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | tonemap | 1005 | 959 | slang | 10 |
| 113 | 1.05x | README.md: Size of the source in tokens | sieve | 92 | 88 | C# | 14-31 |
| 114 | 1.04x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | cas | 669 | 641 | slang | 10 |
| 115 | 1.04x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | easu | 2280 | 2187 | rust-gpu | 10 |
| 116 | 1.04x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | shadow | 523 | 504 | slang | 10 |
| 117 | 1.03x | bench/modules/README.md: image, interpreters: size of the source | tokens | 264 (fledge interp) | 256 | python | 16.4 |

## Won by another Fledge mode (35 rows)

The best value is Fledge's, but of another mode than the one compared above: the fast build, one thread, or code
written out by hand. The last column says whether the compared mode alone would be first too.

| table | row | compared | best | best is | best of the others | compared mode first |
|---|---|---:|---:|---|---|---|
| README.md: Fledge vs Zero 0.3.4: build time | fib(42) | 59 | 44 | Fledge fast | 56 (C) | no |
| README.md: Fledge vs Zero 0.3.4: build time | collatz, 5M | 56 | 43 | Fledge fast | 53 (C) | no |
| README.md: Benchmark index: Real shaders | gltf_pbr | 18.7 | 16.5 | fledge via SPIR-V | 75.6 (original) | yes |
| README.md: compile time, ms | blur | 5.6 | 5.2 | fledge via SPIR-V | 5.8 (wgsl) | yes |
| README.md: compile time, ms | mandel | 5.5 | 5 | fledge via SPIR-V | 5.5 (wgsl) | yes |
| README.md: compile time, ms | pbr | 6 | 5.7 | fledge via SPIR-V | 5.8 (wgsl) | no |
| README.md: compile time, ms | reduce | 5.2 | 4.8 | fledge via SPIR-V | 5.6 (wgsl) | yes |
| README.md: compile time, ms | particles | 5.3 | 4.7 | fledge via SPIR-V | 5.5 (wgsl) | yes |
| bench/flagship/README.md: logscope binary size | as built | 583 | 292 | Fledge fast | 2239 (Rust) | yes |
| bench/flagship/README.md: logscope binary size | stripped | 527 | 269 | Fledge fast | 1883 (Rust) | yes |
| bench/generics/README.md: Build time of the benchmark, milliseconds | check only | 4.72 | 3.92 | Fledge, hand-written | 31.7 (C) | yes |
| bench/jobs/README.md: Run time, seconds | move | 0.00623 | 0.00584 | fledge | 0.174 (rust crossbeam) | yes |
| bench/jobs/README.md: Run time, seconds | hist | 0.575 | 0.0395 | fledge --release, 1 thread | 0.511 (rust rayon) | no |
| bench/jobs/README.md: Peak memory, MB | ecs | 16.1 | 14.5 | fledge --release, 1 thread | 14.9 (c++ threads) | no |
| bench/jobs/README.md: Peak memory, MB | hist | 1.9 | 1.2 | fledge --release, 1 thread | 3 (rust rayon) | yes |
| bench/modules/README.md: jobs: Compiled: size | binary, KB | 180 | 164 | fledge | 479 (rust) | yes |
| bench/modules/README.md: websocket: Compiled: peak memory, MB | 20,000 round trips of 100 B | 2.4 | 2.3 | fledge | 2.6 (rust) | yes |
| bench/modules/README.md: websocket: Compiled: size | binary, KB | 251 | 220 | fledge | 619 (rust) | yes |
| bench/modules/README.md: mail: Compiled: run time, seconds | 2,000 messages | 0.292 | 0.257 | fledge | 0.261 (c) | no |
| bench/modules/README.md: llm: Compiled: run time, seconds | 2,000 requests | 0.129 | 0.124 | fledge | 0.126 (c) | no |
| bench/modules/README.md: time: Compiled: run time, seconds | now | 0.36 | 0.345 | fledge | 0.355 (c) | no |
| bench/modules/README.md: zip: Compiled: run time, seconds | decompress | 0.034 | 0.0328 | fledge | 0.0359 (c) | yes |
| bench/modules/README.md: config: Compiled: size of the program, KB | toml | 206 | 125 | fledge | 668 (rust) | yes |
| bench/modules/README.md: fs: Compiled: size of the program, KB | copy | 90 | 73 | fledge | 488 (rust) | yes |
| bench/modules/README.md: log: Compiled: run time, seconds | text | 0.458 | 0.439 | fledge | 3.57 (rust) | yes |
| bench/parallel/README.md: Compiled languages: Run time at 28 threads, seconds | psort 50_000_000 | 0.151 | 0.144 | Fledge fast | 0.176 (Rust) | yes |
| bench/parallel/README.md: Compiled languages: Speedup, 28 threads over 1 thread (higher is better) | ptree 20 | 4.7 | 6.8 | Fledge fast | 4.6 (Go) | yes |
| bench/parallel/README.md: Per workload: run time by threads | 28 threads | 0.151 | 0.144 | Fledge fast | 0.176 (Rust) | yes |
| bench/shaders/README.md: compile time, ms | blur | 5.6 | 5.2 | fledge via SPIR-V | 5.8 (wgsl) | yes |
| bench/shaders/README.md: compile time, ms | mandel | 5.5 | 5 | fledge via SPIR-V | 5.5 (wgsl) | yes |
| bench/shaders/README.md: compile time, ms | pbr | 6 | 5.7 | fledge via SPIR-V | 5.8 (wgsl) | no |
| bench/shaders/README.md: compile time, ms | reduce | 5.2 | 4.8 | fledge via SPIR-V | 5.6 (wgsl) | yes |
| bench/shaders/README.md: compile time, ms | particles | 5.3 | 4.7 | fledge via SPIR-V | 5.5 (wgsl) | yes |
| bench/threads/README.md: Peak memory, MB | psum | 1.9 | 1.2 | fledge --release, 1 thread | 1.5 (rust rayon, 1 thread) | no |
| bench/shaders/real/README.md: Results: compile time, ms | gltf_pbr | 18.7 | 16.5 | fledge via SPIR-V | 75.6 (original) | yes |

## Why some rows are not won

Written by hand in bench/losses-notes.md; bench/losses.py adds it to the end of LOSSES.md.

**matrix multiply, ASM ARM opt.** The gap has two parts, separated with variants of the same program (M3 Ultra,
best of 15 interleaved runs, 19 December 2026, load 27; all print the same sum):

| variant | rounding | seconds |
|---|---|---:|
| asm opt: 4 x 8 elements of `c` kept in registers, `k` innermost | fused multiply-add | 0.032 |
| the same asm with `fmul` and `fadd` | exact | 0.049 |
| C with the same blocks written by hand, `clang -O3` | fused | 0.031 |
| C with the same blocks, `clang -O3 -ffp-contract=off` | exact | 0.052 |
| the C program of the table, `clang -O3` | fused | 0.076 |
| the C program of the table, `clang -O3 -ffp-contract=off` | exact | 0.076 |
| Fledge release | exact | 0.077 |

- `clang -O3` joins a multiplication and an addition into one fused instruction on ARM by default, so the C and C++
  rows of the table have it. In the plain loop it changes nothing: each step waits for loads and stores of `c`.
- Keeping a block of `c` in registers is worth about 1.5x with exact rounding. Only on top of that does fusing
  help, another 1.6x.
- Fledge rounds each operation, so that a program prints the same in every mode and on every machine, and has no
  switch for fusing. With exact rounding even the hand-written asm needs 0.049 s, so this row cannot be won; about
  0.05 s is the goal of the loop optimisation that is being worked on (branch claude/loop-blocking).

**collatz, ASM ARM opt.** The asm does all halvings in a row at once (count the trailing zeros, shift), an algorithm
other than the one in the source of all the other languages. Fledge ties with Rust, C and C++.

**sieve, ASM ARM opt.** The asm splits the loop by hand and counts with vector code. Fledge is the fastest of the
compiled languages.

**words, C.** The C program does less than the other languages' versions, which the README notes: it writes the text
into one buffer, while the others make a text for each of the 3 million words and join them. Fledge is the fastest of
those that do. Unofficial numbers of 19 December (M3 Ultra, load 45, best of 15 interleaved runs):

| variant | seconds |
|---|---:|
| C, the program of the table | 0.088 |
| Fledge, the program of the table | 0.166 |
| the same, with the text written directly, as in C | 0.126 |
| the same two with `split` in a `for` that makes no array (claude/memory-footprint) | 0.149 and 0.109 |

The last line is provisional: that commit (4f879829) has a memory error and is being corrected.

Written as in C the row would still be lost, so the program stays the same as in Rust and Go. What is left in that
variant, measured inside the program: making the text 35 against 26 ms, counting 63 against 54, sorting 7.5 against 2.7.
