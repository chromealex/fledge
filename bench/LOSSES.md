# Losses: rows where Fledge is not the best

Made by `python3 bench/losses.py > bench/LOSSES.md` from the tables of README.md, bench/modules/README.md and
bench/*/README.md. Fledge = `fledge --release` in compiled tables, the best Fledge mode (run, interp) in
interpreter and scripting tables. Gap = Fledge / best (best / Fledge where higher is better). Rows within the
tie tolerance of marks.py are 🟢 and not listed. Load = load average while the table was measured.

Baseline for 1.0: every table measured again on 18 December 2026 after all feature branches were merged
(integration commit 3a139f9), Apple M3 Ultra, macOS 15.6, with other software and agents running; best of 5
where the runner has --min, else median of 5 (scripting, generics, f32, shaders, jobs, llm, mail, websocket).
Not measured again: the old 2-core Xeon table (left out here), source tokens of the module tables.

385 rows in all. Three lists: speed (run time, throughput, latency, build time), memory, size.

## Speed: run time, throughput, latency, build time (134 rows)

| # | gap | table | row | Fledge | best | best is | load |
|---:|---:|---|---|---:|---:|---|---:|
| 1 | 14.56x | bench/jobs/README.md: Run time, seconds | hist | 0.575 | 0.0395 | fledge --release, 1 thread | 19.8 |
| 2 | 6.17x | bench/modules/README.md: terminal, interpreters: run time, seconds | progress, 1M | 0.214 (fledge run) | 0.0347 | luajit | 22.4 |
| 3 | 5.00x | bench/embed/README.md: Embedded interpreters: game-script work | start and load the script | 0.5 (Fledge interp) | 0.1 | Lua 5.5 | 11-21 |
| 4 | 4.15x | bench/modules/README.md: c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up) | text | 22.8 (fledge run) | 5.5 | luajit | 9.1 |
| 5 | 3.98x | bench/embed/README.md: Embedded interpreters: game-script work | host → script, 1M calls | 88.7 (Fledge interp) | 22.3 | Lua 5.5 | 11-21 |
| 6 | 3.15x | bench/modules/README.md: encoding: Interpreters: run time, seconds (fledge run includes compiling to machine code) | numbers | 0.0894 (fledge run) | 0.0284 | bun | 13.8 |
| 7 | 3.05x | bench/generics/README.md: Build time of the benchmark, milliseconds | optimised build | 213 | 69.8 | C | 24 |
| 8 | 2.80x | bench/modules/README.md: fs: Compiled: run time, seconds | walk | 0.0677 | 0.0242 | c | 17.1 |
| 9 | 2.75x | bench/modules/README.md: fs: Interpreters: run time, seconds (fledge run includes compiling to machine code) | copy | 3.02 (fledge run) | 1.1 | bun | 17.1 |
| 10 | 2.61x | bench/threads/README.md: Run time, seconds | pipe | 1.4 | 0.537 | rust crossbeam | 34.7 |
| 11 | 2.56x | bench/modules/README.md: crypto: Interpreters: run time, seconds | hash | 1 (fledge interp) | 0.39 | python | 11 |
| 12 | 2.49x | bench/modules/README.md: json: Interpreters: run time, seconds (fledge run includes compiling to machine code) | write | 0.11 (fledge run) | 0.0442 | bun | 13.8 |
| 13 | 2.34x | README.md: Run time, Apple M3 Ultra | matrix multiply, 800x800 | 0.0763 | 0.0326 | ASM ARM opt | 10 |
| 14 | 2.25x | bench/modules/README.md: config: Interpreters: run time, seconds (fledge run includes compiling to machine code) | env | 0.134 (fledge run) | 0.0595 | bun | 9.4 |
| 15 | 2.10x | bench/shaders/real/README.md: Results: GPU time, ms | easu 1080p | 0.269 | 0.128 | slang | 10 |
| 16 | 2.07x | bench/modules/README.md: json: Interpreters: run time, seconds (fledge run includes compiling to machine code) | parse | 0.0707 (fledge run) | 0.0342 | bun | 13.8 |
| 17 | 1.98x | bench/modules/README.md: terminal, interpreters: run time, seconds | style, 1M | 0.275 (fledge run) | 0.139 | bun | 22.4 |
| 18 | 1.97x | bench/modules/README.md: jobs: Interpreters: run time, seconds | 1,000,000 tasks | 0.747 (fledge run) | 0.38 | node | 11 |
| 19 | 1.90x | README.md: Run time, Apple M3 Ultra | words | 0.156 | 0.0819 | C | 10 |
| 20 | 1.89x | bench/jobs/README.md: Run time, seconds | ring | 0.54 | 0.286 | rust crossbeam | 19.8 |
| 21 | 1.86x | bench/modules/README.md: sqlite: Compiled: run time, seconds | query | 0.186 | 0.1 | c | 14 |
| 22 | 1.83x | bench/threads/README.md: Run time, seconds | pmap | 0.0761 | 0.0416 | rust std::thread | 34.7 |
| 23 | 1.81x | bench/generics/README.md: Run time of generic code, seconds | `Stack[T]` with `T?`, 53M push and pop | 0.26 | 0.144 | C | 24 |
| 24 | 1.69x | bench/modules/README.md: json: Interpreters: run time, seconds (fledge run includes compiling to machine code) | read | 0.0603 (fledge run) | 0.0356 | bun | 13.8 |
| 25 | 1.69x | bench/modules/README.md: config: Interpreters: run time, seconds (fledge run includes compiling to machine code) | toml | 0.0774 (fledge run) | 0.0457 | bun | 9.4 |
| 26 | 1.64x | bench/modules/README.md: regex: Compiled: run time, seconds | captures | 0.055 | 0.0335 | c | 14.9 |
| 27 | 1.63x | bench/modules/README.md: process: Interpreters: run time, seconds (fledge run includes compiling to machine code) | capture | 0.141 (fledge run) | 0.0863 | bun | 10.1 |
| 28 | 1.59x | bench/modules/README.md: image: run time, seconds | png-read | 0.151 | 0.095 | rust image | 19.0 |
| 29 | 1.58x | README.md: Benchmark index: Real shaders | easu 4K | 0.744 | 0.471 | slang | 10 |
| 30 | 1.58x | bench/shaders/real/README.md: Results: GPU time, ms | easu 4K | 0.744 | 0.471 | slang | 10 |
| 31 | 1.57x | bench/modules/README.md: process: Interpreters: run time, seconds (fledge run includes compiling to machine code) | spawn | 2.17 (fledge interp) | 1.38 | bun | 10.1 |
| 32 | 1.56x | bench/modules/README.md: math: Compiled: run time, seconds | trig | 0.133 | 0.0852 | rust | 12.2 |
| 33 | 1.56x | bench/modules/README.md: image, interpreters: run time, seconds | jpeg-write | 0.198 (fledge interp) | 0.127 | python | 16.4 |
| 34 | 1.54x | README.md: Run time, Apple M3 Ultra | collatz, 5M | 0.634 | 0.411 | ASM ARM opt | 10 |
| 35 | 1.53x | bench/embed/README.md: Embedded interpreters: game-script work | 1M string events (dispatch on the name, some text building) | 152.2 (Fledge interp) | 99.7 | Lua 5.5 | 11-21 |
| 36 | 1.48x | bench/modules/README.md: terminal: run time, seconds | style, 1M | 0.16 | 0.108 | c | 13.5 |
| 37 | 1.48x | README.md: Start-up: hello world | hello world | 3.42 (Fledge interp) | 2.31 | LuaJIT | 8 |
| 38 | 1.47x | bench/modules/README.md: image: run time, seconds | jpeg-read | 0.0755 | 0.0512 | rust image | 19.0 |
| 39 | 1.46x | bench/modules/README.md: math: Interpreters: run time, seconds (fledge run includes compiling to machine code) | trig | 0.137 (fledge run) | 0.0938 | luajit | 12.2 |
| 40 | 1.44x | bench/modules/README.md: terminal: run time, seconds | progress, 1M | 0.126 | 0.0873 | c | 13.5 |
| 41 | 1.44x | README.md: Run time, Apple M3 Ultra | sieve, 50M | 0.148 | 0.103 | ASM ARM opt | 10 |
| 42 | 1.42x | bench/modules/README.md: json: Compiled: run time, seconds | write | 0.0527 | 0.0372 | rust | 13.8 |
| 43 | 1.39x | bench/modules/README.md: math: Interpreters: run time, seconds (fledge run includes compiling to machine code) | explog | 0.0944 (fledge run) | 0.0678 | luajit | 12.2 |
| 44 | 1.34x | README.md: Fledge vs Zero 0.3.4: build time | fib(42) | 59 | 44 | Fledge fast | 24 |
| 45 | 1.33x | bench/modules/README.md: c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up) | add | 1.2 (fledge run) | 0.9 | luajit | 9.1 |
| 46 | 1.32x | bench/shaders/real/README.md: Results: GPU time, ms | cas 1080p | 0.099 | 0.075 | rust-gpu | 10 |
| 47 | 1.32x | bench/modules/README.md: llm: Interpreters: run time, seconds | stream, 200,000 pieces | 0.079 (fledge run) | 0.06 | bun | 15 |
| 48 | 1.30x | bench/modules/README.md: crypto: Compiled: run time, seconds | sign | 1.63 | 1.25 | rust | 11 |
| 49 | 1.30x | README.md: Fledge vs Zero 0.3.4: build time | collatz, 5M | 56 | 43 | Fledge fast | 24 |
| 50 | 1.30x | bench/modules/README.md: postgres: Interpreters: run time, seconds | query | 0.147 (fledge run) | 0.113 | php | 12 |
| 51 | 1.29x | bench/modules/README.md: csv: Interpreters: run time, seconds (fledge run includes compiling to machine code) | write | 0.335 (fledge run) | 0.259 | php | 14.5 |
| 52 | 1.27x | bench/modules/README.md: postgres: Compiled: run time, seconds | query | 0.0639 | 0.0503 | c | 12 |
| 53 | 1.27x | bench/modules/README.md: http: Server, compiled: latency under load, ms | hello p99 | 1.04 | 0.82 | rust | 17 |
| 54 | 1.24x | bench/modules/README.md: image: run time, seconds | png-write | 0.149 | 0.12 | rust image | 19.0 |
| 55 | 1.22x | bench/modules/README.md: window: run time, seconds | shapes, 1000 frames | 0.28 | 0.23 | c | 31.4 |
| 56 | 1.22x | bench/modules/README.md: window: time per frame, ms | shapes | 0.28 | 0.23 | c | 31.4 |
| 57 | 1.21x | README.md: Benchmark index: Real shaders | taa | 19.9 | 16.5 | original | 10 |
| 58 | 1.21x | bench/shaders/real/README.md: Results: compile time, ms | taa | 19.9 | 16.5 | original | 10 |
| 59 | 1.19x | bench/modules/README.md: encoding: Interpreters: run time, seconds (fledge run includes compiling to machine code) | hex | 0.0352 (fledge interp) | 0.0295 | bun | 13.8 |
| 60 | 1.19x | bench/modules/README.md: points (value structs): Compiled: run time, seconds | 1000k points x 50 | 0.0921 | 0.0773 | rust | 31.8 |
| 61 | 1.18x | bench/modules/README.md: encoding: Interpreters: run time, seconds (fledge run includes compiling to machine code) | base64 | 0.0355 (fledge interp) | 0.03 | bun | 13.8 |
| 62 | 1.18x | bench/generics/README.md: Build time of the benchmark, milliseconds | check only | 5.32 | 4.5 | Fledge, hand-written | 24 |
| 63 | 1.15x | bench/modules/README.md: crypto: Compiled: run time, seconds | hash | 0.925 | 0.803 | rust | 11 |
| 64 | 1.15x | bench/modules/README.md: regex: Compiled: run time, seconds | ips | 0.113 | 0.0982 | rust | 14.9 |
| 65 | 1.14x | README.md: Benchmark index: Real shaders | tonemap | 13.9 | 12.2 | original | 10 |
| 66 | 1.14x | bench/shaders/real/README.md: Results: compile time, ms | tonemap | 13.9 | 12.2 | original | 10 |
| 67 | 1.14x | bench/modules/README.md: collections: Compiled: run time, seconds | counter | 0.0357 | 0.0314 | c++ | 9.3 |
| 68 | 1.14x | bench/modules/README.md: regex: Interpreters: run time, seconds (fledge run includes compiling to machine code) | captures | 0.0607 (fledge run) | 0.0534 | bun | 14.9 |
| 69 | 1.14x | bench/modules/README.md: mail: Compiled: run time, seconds | 2,000 messages | 0.292 | 0.257 | fledge | 12 |
| 70 | 1.14x | bench/modules/README.md: llm: Interpreters: run time, seconds | 2,000 requests | 0.134 (fledge interp) | 0.118 | bun | 15 |
| 71 | 1.13x | README.md: Benchmark index: Real shaders | gltf_pbr | 18.7 | 16.5 | fledge via SPIR-V | 10 |
| 72 | 1.13x | bench/shaders/real/README.md: Results: compile time, ms | gltf_pbr | 18.7 | 16.5 | fledge via SPIR-V | 10 |
| 73 | 1.13x | bench/modules/README.md: crypto: Interpreters: run time, seconds | encrypt | 0.361 (fledge interp) | 0.32 | php | 11 |
| 74 | 1.13x | README.md: compile time, ms | particles | 5.3 | 4.7 | fledge via SPIR-V | ? |
| 75 | 1.13x | bench/shaders/README.md: compile time, ms | particles | 5.3 | 4.7 | fledge via SPIR-V | 10.7 |
| 76 | 1.13x | bench/modules/README.md: crypto: Compiled: run time, seconds | encrypt | 0.284 | 0.252 | c | 11 |
| 77 | 1.12x | bench/modules/README.md: mail: Compiled: run time, seconds | 200 messages | 0.038 | 0.034 | rust | 12 |
| 78 | 1.11x | bench/modules/README.md: regex: Compiled: run time, seconds | ignorecase | 0.0415 | 0.0373 | rust | 14.9 |
| 79 | 1.11x | bench/modules/README.md: math: Compiled: run time, seconds | explog | 0.0906 | 0.0815 | rust | 12.2 |
| 80 | 1.11x | README.md: Benchmark index: Real shaders | bloom_down | 706 | 637 | slang | 10 |
| 81 | 1.10x | README.md: compile time, ms | mandel | 5.5 | 5 | fledge via SPIR-V | ? |
| 82 | 1.10x | bench/shaders/README.md: compile time, ms | mandel | 5.5 | 5 | fledge via SPIR-V | 10.7 |
| 83 | 1.10x | bench/shaders/real/README.md: Results: GPU time, ms | tonemap 1080p | 0.088 | 0.08 | slang via SPIR-V | 10 |
| 84 | 1.10x | bench/modules/README.md: random: Compiled: run time, seconds | floats | 0.0531 | 0.0484 | rust | 11.4 |
| 85 | 1.10x | bench/modules/README.md: crypto: Compiled: run time, seconds | password | 1.26 | 1.15 | rust | 11 |
| 86 | 1.09x | README.md: Benchmark index: Real shaders | rcas | 692 | 632 | slang | 10 |
| 87 | 1.08x | README.md: compile time, ms | reduce | 5.2 | 4.8 | fledge via SPIR-V | ? |
| 88 | 1.08x | bench/shaders/README.md: compile time, ms | reduce | 5.2 | 4.8 | fledge via SPIR-V | 10.7 |
| 89 | 1.08x | bench/modules/README.md: postgres: Interpreters: run time, seconds | lookup | 0.41 (fledge interp) | 0.379 | php | 12 |
| 90 | 1.08x | bench/threads/README.md: Run time, seconds | psum | 0.187 | 0.173 | rust rayon | 34.7 |
| 91 | 1.08x | bench/modules/README.md: audio: run time, seconds | mix, 48000 | 0.41 | 0.38 | rust | 20.6 |
| 92 | 1.08x | README.md: compile time, ms | blur | 5.6 | 5.2 | fledge via SPIR-V | ? |
| 93 | 1.08x | bench/shaders/README.md: compile time, ms | blur | 5.6 | 5.2 | fledge via SPIR-V | 10.7 |
| 94 | 1.08x | bench/modules/README.md: collections: Interpreters: run time, seconds (fledge run includes compiling to machine code) | set | 0.0927 (fledge run) | 0.0862 | luajit | 9.3 |
| 95 | 1.07x | README.md: Benchmark index: Real shaders | bloom_up | 22.5 | 21 | original | 10 |
| 96 | 1.07x | bench/shaders/real/README.md: Results: compile time, ms | bloom_up | 22.5 | 21 | original | 10 |
| 97 | 1.07x | bench/embed/README.md: Embedded interpreters: game-script work | script → host, 5M calls (fledge_value host function) | 93.9 (Fledge interp) | 87.8 | Lua 5.5 | 11-21 |
| 98 | 1.07x | bench/modules/README.md: collections: Compiled: run time, seconds | heap | 0.127 | 0.119 | rust | 9.3 |
| 99 | 1.07x | bench/jobs/README.md: Run time, seconds | move | 0.00623 | 0.00584 | fledge | 19.8 |
| 100 | 1.07x | README.md: Benchmark index: Real shaders | bloom_down | 17.8 | 16.7 | original | 10 |
| 101 | 1.07x | bench/shaders/real/README.md: Results: compile time, ms | bloom_down | 17.8 | 16.7 | original | 10 |
| 102 | 1.06x | bench/modules/README.md: postgres: Interpreters: run time, seconds | insert | 0.405 (fledge interp) | 0.381 | php | 12 |
| 103 | 1.06x | README.md: Benchmark index: Real shaders | scan 16M | 0.204 | 0.192 | original | 10 |
| 104 | 1.06x | bench/shaders/real/README.md: Results: GPU time, ms | scan 16M | 0.204 | 0.192 | original | 10 |
| 105 | 1.06x | README.md: Benchmark index: Real shaders | gltf_pbr | 1774 | 1676 | slang | 10 |
| 106 | 1.06x | bench/modules/README.md: zip: Compiled: run time, seconds | archive | 0.113 | 0.107 | c | 16 |
| 107 | 1.05x | README.md: compile time, ms | pbr | 6 | 5.7 | fledge via SPIR-V | ? |
| 108 | 1.05x | bench/shaders/README.md: compile time, ms | pbr | 6 | 5.7 | fledge via SPIR-V | 10.7 |
| 109 | 1.05x | bench/modules/README.md: sqlite: Compiled: run time, seconds | insert | 0.0752 | 0.0715 | rust | 14 |
| 110 | 1.05x | bench/modules/README.md: vector: run time, seconds | transform, 1000k x 100 | 0.1 | 0.0953 | c | 15.1 |
| 111 | 1.05x | bench/modules/README.md: c, compiled: time per call, nanoseconds (the loop included) | text | 5.64 | 5.38 | c | 9.1 |
| 112 | 1.05x | bench/modules/README.md: c, compiled: run time, seconds | text, 50M calls | 0.282 | 0.269 | c | 9.1 |
| 113 | 1.05x | README.md: Benchmark index: Real shaders | tonemap | 1005 | 959 | slang | 10 |
| 114 | 1.05x | README.md: Fledge vs Zero: 25 mistakes in both | found by the compiler | 21 | 22 | Zero | 24-34 |
| 115 | 1.05x | bench/modules/README.md: regex: Interpreters: run time, seconds (fledge run includes compiling to machine code) | ignorecase | 0.0485 (fledge run) | 0.0463 | bun | 14.9 |
| 116 | 1.05x | README.md: GPU time, ms | reduce | 0.159 | 0.152 | glsl | ? |
| 117 | 1.05x | bench/shaders/README.md: GPU time, ms | reduce | 0.159 | 0.152 | glsl | 10.7 |
| 118 | 1.04x | README.md: Benchmark index: Real shaders | cas | 669 | 641 | slang | 10 |
| 119 | 1.04x | bench/modules/README.md: time: Compiled: run time, seconds | now | 0.36 | 0.345 | fledge | 14.6 |
| 120 | 1.04x | bench/modules/README.md: log: Compiled: run time, seconds | text | 0.458 | 0.439 | fledge | 11.7 |
| 121 | 1.04x | README.md: Benchmark index: Real shaders | easu | 2280 | 2187 | rust-gpu | 10 |
| 122 | 1.04x | bench/modules/README.md: encoding: Compiled: run time, seconds | numbers | 0.0172 | 0.0165 | rust | 13.8 |
| 123 | 1.04x | bench/modules/README.md: llm: Compiled: run time, seconds | 2,000 requests | 0.129 | 0.124 | fledge | 15 |
| 124 | 1.04x | bench/modules/README.md: sqlite: Compiled: run time, seconds | lookup | 0.47 | 0.452 | c | 14 |
| 125 | 1.04x | bench/modules/README.md: audio: run time, seconds | tones, 1000 | 0.158 | 0.152 | rust | 20.6 |
| 126 | 1.04x | bench/shaders/real/README.md: Results: GPU time, ms | shadow 1080p | 0.265 | 0.255 | slang | 10 |
| 127 | 1.04x | bench/modules/README.md: crypto: Interpreters: run time, seconds | password | 1.34 (fledge interp) | 1.29 | php | 11 |
| 128 | 1.04x | README.md: Benchmark index: Real shaders | shadow | 523 | 504 | slang | 10 |
| 129 | 1.04x | bench/modules/README.md: zip: Compiled: run time, seconds | decompress | 0.034 | 0.0328 | fledge | 16 |
| 130 | 1.04x | README.md: GPU time, ms | mandel | 0.343 | 0.331 | slang via SPIR-V | ? |
| 131 | 1.04x | bench/shaders/README.md: GPU time, ms | mandel | 0.343 | 0.331 | slang via SPIR-V | 10.7 |
| 132 | 1.03x | README.md: Benchmark index: Real shaders | shadow 4K | 0.802 | 0.775 | slang via SPIR-V | 10 |
| 133 | 1.03x | bench/shaders/real/README.md: Results: GPU time, ms | shadow 4K | 0.802 | 0.775 | slang via SPIR-V | 10 |
| 134 | 1.03x | README.md: Run time, Apple M3 Ultra | n-body, 5M steps | 0.121 | 0.117 | ASM ARM opt | 10 |

## Peak memory (139 rows)

| # | gap | table | row | Fledge | best | best is | load |
|---:|---:|---|---|---:|---:|---|---:|
| 1 | 180.88x | bench/modules/README.md: csv: Compiled: peak memory, MB | stream | 307.5 | 1.7 | rust | 14.5 |
| 2 | 78.59x | bench/modules/README.md: postgres: Compiled: peak memory, MB | lookup | 323 | 4.11 | rust | 12 |
| 3 | 67.85x | bench/modules/README.md: time: Compiled: peak memory, MB | parse | 88.2 | 1.3 | c | 14.6 |
| 4 | 32.32x | bench/modules/README.md: sqlite: Compiled: peak memory, MB | query | 138 | 4.27 | c | 14 |
| 5 | 29.13x | bench/modules/README.md: csv: Interpreters: peak memory, MB | stream | 317.5 (fledge run) | 10.9 | python | 14.5 |
| 6 | 28.00x | bench/modules/README.md: http: Client, compiled: download throughput, MB/s | peak memory, MB | 140 | 5 | c | 15 |
| 7 | 25.60x | bench/modules/README.md: cli: Compiled: peak memory, MB | parse | 89.6 | 3.5 | rust | 8.6 |
| 8 | 18.04x | bench/modules/README.md: config: Compiled: peak memory, MB | env | 653.2 | 36.2 | rust | 9.4 |
| 9 | 17.47x | bench/modules/README.md: cli: Compiled: peak memory, MB | help | 55.9 | 3.2 | rust | 8.6 |
| 10 | 9.86x | bench/modules/README.md: sqlite: Interpreters: peak memory, MB | query | 144 (fledge interp) | 14.6 | python | 14 |
| 11 | 8.27x | bench/modules/README.md: llm: Compiled: peak memory, MB | stream, 200,000 pieces | 105.9 | 12.8 | rust | 15 |
| 12 | 6.96x | bench/modules/README.md: cli: Interpreters: peak memory, MB | parse | 97.4 (fledge interp) | 14 | python | 8.6 |
| 13 | 6.55x | bench/modules/README.md: time: Interpreters: peak memory, MB | parse | 92.3 (fledge interp) | 14.1 | python | 14.6 |
| 14 | 6.53x | bench/modules/README.md: sqlite: Compiled: peak memory, MB | insert | 30.7 | 4.7 | c | 14 |
| 15 | 5.74x | bench/modules/README.md: time: Interpreters: peak memory, MB | format | 10.9 (fledge run) | 1.9 | luajit | 14.6 |
| 16 | 5.63x | bench/modules/README.md: llm: Compiled: peak memory, MB | 2,000 requests | 19.7 | 3.5 | rust | 15 |
| 17 | 5.12x | bench/modules/README.md: csv: Compiled: peak memory, MB | write | 158.8 | 31 | rust | 14.5 |
| 18 | 5.12x | bench/modules/README.md: sqlite: Compiled: peak memory, MB | lookup | 21.9 | 4.28 | c | 14 |
| 19 | 4.92x | bench/threads/README.md: Peak memory, MB | ptree | 139.2 | 28.3 | rust std::thread | 34.7 |
| 20 | 4.88x | bench/modules/README.md: zip: Compiled: peak memory, MB | archive | 60 | 12.3 | c | 16 |
| 21 | 4.71x | bench/modules/README.md: unicode: Compiled: peak memory, MB | count | 82.4 | 17.5 | rust | 15.6 |
| 22 | 4.58x | bench/modules/README.md: fs: Compiled: peak memory, MB | walk | 5.5 | 1.2 | c | 17.1 |
| 23 | 4.42x | README.md: Peak memory, Apple M3 Ultra | words | 110 | 24.9 | C | 10 |
| 24 | 4.16x | bench/modules/README.md: mail: Compiled: peak memory, MB | 200 messages | 7.9 | 1.9 | rust | 12 |
| 25 | 4.12x | bench/modules/README.md: cli: Interpreters: peak memory, MB | help | 67.1 (fledge run) | 16.3 | ruby | 8.6 |
| 26 | 3.99x | bench/modules/README.md: csv: Interpreters: peak memory, MB | write | 182.2 (fledge run) | 45.7 | ruby | 14.5 |
| 27 | 3.86x | bench/modules/README.md: mail: Compiled: peak memory, MB | 2,000 messages | 8.5 | 2.2 | rust | 12 |
| 28 | 3.82x | bench/modules/README.md: postgres: Compiled: peak memory, MB | query | 46.2 | 12.1 | c | 12 |
| 29 | 3.71x | bench/modules/README.md: math: Interpreters: peak memory, MB | trig | 5.2 (fledge interp) | 1.4 | lua | 12.2 |
| 30 | 3.58x | bench/modules/README.md: llm: Interpreters: peak memory, MB | stream, 200,000 pieces | 112.4 (fledge interp) | 31.4 | python | 15 |
| 31 | 3.53x | bench/modules/README.md: math: Interpreters: peak memory, MB | explog | 5.3 (fledge interp) | 1.5 | lua | 12.2 |
| 32 | 3.47x | bench/modules/README.md: collections: Interpreters: peak memory, MB | counter | 13.2 (fledge interp) | 3.8 | luajit | 9.3 |
| 33 | 3.47x | bench/modules/README.md: random: Interpreters: peak memory, MB | ints | 5.2 (fledge interp) | 1.5 | lua | 11.4 |
| 34 | 3.46x | README.md: Peak memory, Apple M3 Ultra | sort | 83.4 | 24.1 | C | 10 |
| 35 | 3.44x | bench/modules/README.md: terminal, interpreters: peak memory, MB | progress | 5.5 (fledge interp) | 1.6 | luajit | 22.4 |
| 36 | 3.27x | bench/modules/README.md: zip: Compiled: peak memory, MB | decompress | 122 | 37.3 | c | 16 |
| 37 | 3.24x | bench/modules/README.md: terminal, interpreters: peak memory, MB | style | 5.5 (fledge interp) | 1.7 | luajit | 22.4 |
| 38 | 3.05x | README.md: Peak memory, run from source | nbody | 4.52 (Fledge interp) | 1.48 | Lua 5.5 | 8 |
| 39 | 2.96x | README.md: Peak memory, run from source | hello world | 4.12 (Fledge interp) | 1.39 | LuaJIT | 8 |
| 40 | 2.94x | bench/modules/README.md: c, interpreters: peak memory, MB | add | 5 (fledge interp) | 1.7 | luajit | 9.1 |
| 41 | 2.93x | bench/modules/README.md: random: Interpreters: peak memory, MB | floats | 4.4 (fledge interp) | 1.5 | lua | 11.4 |
| 42 | 2.92x | bench/modules/README.md: log: Interpreters: peak memory, MB | jsonl | 44.6 (fledge interp) | 15.3 | python | 11.7 |
| 43 | 2.88x | bench/modules/README.md: c, interpreters: peak memory, MB | text | 4.9 (fledge interp) | 1.7 | luajit | 9.1 |
| 44 | 2.87x | README.md: Peak memory, run from source | fib | 4.22 (Fledge interp) | 1.47 | Lua 5.5 | 8 |
| 45 | 2.87x | README.md: Peak memory, run from source | collatz | 4.22 (Fledge interp) | 1.47 | Lua 5.5 | 8 |
| 46 | 2.78x | bench/flagship/README.md: logscope peak memory | 1 thread | 1983 | 713 | Rust | 26 |
| 47 | 2.75x | bench/embed/README.md: Peak memory of the host process | script → host, 5M calls (fledge_value host function) | 4.4 (Fledge interp) | 1.6 | Lua 5.5 | 11-21 |
| 48 | 2.75x | bench/embed/README.md: Peak memory of the host process | script → host, 5M calls (C function: fledge_extern / lua_CFunction) | 4.4 (Fledge interp) | 1.6 | Lua 5.5 | 11-21 |
| 49 | 2.75x | bench/embed/README.md: Peak memory of the host process | host → script, 1M calls | 4.4 (Fledge interp) | 1.6 | Lua 5.5 | 11-21 |
| 50 | 2.75x | bench/embed/README.md: Peak memory of the host process | 10k entities × 100 ticks through host functions | 4.4 (Fledge interp) | 1.6 | Lua 5.5 | 11-21 |
| 51 | 2.69x | bench/embed/README.md: Peak memory of the host process | start and load the script | 4.3 (Fledge interp) | 1.6 | Lua 5.5, LuaJIT | 11-21 |
| 52 | 2.67x | README.md: Peak memory, Apple M3 Ultra | text | 104 | 39 | C | 10 |
| 53 | 2.63x | bench/modules/README.md: log: Compiled: peak memory, MB | text | 20 | 7.6 | rust | 11.7 |
| 54 | 2.60x | bench/modules/README.md: sqlite: Interpreters: peak memory, MB | insert | 38.5 (fledge interp) | 14.8 | python | 14 |
| 55 | 2.55x | bench/modules/README.md: collections: Compiled: peak memory, MB | deque | 65.2 | 25.6 | c++ | 9.3 |
| 56 | 2.54x | bench/modules/README.md: log: Compiled: peak memory, MB | jsonl | 39.9 | 15.7 | rust | 11.7 |
| 57 | 2.53x | bench/modules/README.md: collections: Compiled: peak memory, MB | sorted_map | 21.8 | 8.6 | rust | 9.3 |
| 58 | 2.51x | bench/flagship/README.md: logscope peak memory | all cores | 2000 | 797 | Rust | 26 |
| 59 | 2.46x | bench/modules/README.md: crypto: Compiled: peak memory, MB | encrypt | 166 | 67.4 | c | 11 |
| 60 | 2.46x | bench/modules/README.md: audio: peak memory, MB | tones | 3.2 | 1.3 | c | 20.6 |
| 61 | 2.44x | bench/embed/README.md: Peak memory of the host process | 64×64 diffusion field × 200 ticks | 4.4 (Fledge interp) | 1.8 | Lua 5.5 | 11-21 |
| 62 | 2.42x | bench/embed/README.md: Peak memory of the host process | 1M string events (dispatch on the name, some text building) | 4.6 (Fledge interp) | 1.9 | Lua 5.5, LuaJIT | 11-21 |
| 63 | 2.27x | bench/modules/README.md: json: Compiled: peak memory, MB | write | 77.5 | 34.1 | rust | 13.8 |
| 64 | 2.27x | bench/modules/README.md: fs: Compiled: peak memory, MB | copy | 6.8 | 3 | rust | 17.1 |
| 65 | 2.21x | bench/modules/README.md: unicode: Interpreters: peak memory, MB | count | 86 (fledge interp) | 38.9 | php | 15.6 |
| 66 | 2.11x | bench/modules/README.md: regex: Compiled: peak memory, MB | ips | 206.9 | 98 | c | 14.9 |
| 67 | 2.10x | bench/modules/README.md: zip: Compiled: peak memory, MB | compress | 146 | 69.5 | c | 16 |
| 68 | 2.07x | bench/modules/README.md: process: Interpreters: peak memory, MB | spawn | 5.8 (fledge interp) | 2.8 | lua, luajit | 10.1 |
| 69 | 2.05x | bench/modules/README.md: vector: peak memory, MB | particles | 11.9 | 5.8 | c | 15.1 |
| 70 | 2.01x | bench/modules/README.md: regex: Interpreters: peak memory, MB | ips | 211.1 (fledge interp) | 105 | lua | 14.9 |
| 71 | 1.99x | bench/modules/README.md: zip: Interpreters: peak memory, MB | decompress | 126 (fledge interp) | 63.4 | ruby | 16 |
| 72 | 1.98x | bench/modules/README.md: encoding: Compiled: peak memory, MB | numbers | 92.8 | 46.9 | c | 13.8 |
| 73 | 1.98x | bench/modules/README.md: crypto: Compiled: peak memory, MB | hash | 129 | 65.3 | c | 11 |
| 74 | 1.90x | bench/modules/README.md: postgres: Compiled: peak memory, MB | insert | 7.62 | 4.02 | c | 12 |
| 75 | 1.88x | bench/modules/README.md: unicode: Compiled: peak memory, MB | nfc | 67.8 | 36 | rust | 15.6 |
| 76 | 1.86x | bench/modules/README.md: collections: Compiled: peak memory, MB | counter | 7.8 | 4.2 | rust | 9.3 |
| 77 | 1.85x | bench/modules/README.md: sqlite: Interpreters: peak memory, MB | lookup | 26.7 (fledge interp) | 14.4 | python | 14 |
| 78 | 1.80x | bench/modules/README.md: image, interpreters: peak memory, MB | resize | 151.6 (fledge interp) | 84.3 | php | 16.4 |
| 79 | 1.80x | bench/modules/README.md: image: peak memory, MB | png-read | 167 | 93 | rust image | 19.0 |
| 80 | 1.77x | bench/modules/README.md: crypto: Interpreters: peak memory, MB | encrypt | 161 (fledge run) | 91.2 | php | 11 |
| 81 | 1.74x | bench/modules/README.md: encoding: Compiled: peak memory, MB | hex | 225.3 | 129.2 | c | 13.8 |
| 82 | 1.74x | bench/modules/README.md: image: peak memory, MB | jpeg-write | 120 | 69 | c stb | 19.0 |
| 83 | 1.73x | bench/modules/README.md: crypto: Interpreters: peak memory, MB | hash | 133 (fledge interp) | 76.7 | python | 11 |
| 84 | 1.72x | bench/modules/README.md: image: peak memory, MB | jpeg-read | 110 | 64 | c stb | 19.0 |
| 85 | 1.69x | bench/modules/README.md: encoding: Compiled: peak memory, MB | base64 | 182.7 | 107.9 | c | 13.8 |
| 86 | 1.69x | bench/modules/README.md: regex: Compiled: peak memory, MB | replace | 318.1 | 188.3 | c | 14.9 |
| 87 | 1.68x | bench/modules/README.md: regex: Interpreters: peak memory, MB | replace | 322.2 (fledge interp) | 191.3 | lua | 14.9 |
| 88 | 1.68x | README.md: Peak memory, run from source | words | 115 (Fledge run) | 68.4 | LuaJIT | 8 |
| 89 | 1.66x | bench/modules/README.md: unicode: Interpreters: peak memory, MB | case | 90.3 (fledge run) | 54.3 | php | 15.6 |
| 90 | 1.66x | bench/modules/README.md: encoding: Interpreters: peak memory, MB | hex | 229.2 (fledge interp) | 138.1 | python | 13.8 |
| 91 | 1.65x | bench/modules/README.md: image, interpreters: peak memory, MB | jpeg-read | 114.3 (fledge interp) | 69.4 | php | 16.4 |
| 92 | 1.65x | bench/modules/README.md: unicode: Compiled: peak memory, MB | case | 81.5 | 49.5 | rust | 15.6 |
| 93 | 1.64x | bench/modules/README.md: config: Interpreters: peak memory, MB | toml | 72.5 (fledge interp) | 44.2 | python | 9.4 |
| 94 | 1.62x | bench/modules/README.md: log: Interpreters: peak memory, MB | text | 24.8 (fledge interp) | 15.3 | python | 11.7 |
| 95 | 1.60x | bench/modules/README.md: encoding: Interpreters: peak memory, MB | numbers | 97.4 (fledge interp) | 60.9 | ruby | 13.8 |
| 96 | 1.59x | bench/modules/README.md: image, interpreters: peak memory, MB | png-read | 170.8 (fledge interp) | 107.1 | python | 16.4 |
| 97 | 1.59x | bench/modules/README.md: encoding: Interpreters: peak memory, MB | base64 | 186.5 (fledge interp) | 117.1 | python | 13.8 |
| 98 | 1.58x | bench/jobs/README.md: Peak memory, MB | hist | 1.9 | 1.2 | fledge --release, 1 thread | 19.8 |
| 99 | 1.58x | bench/threads/README.md: Peak memory, MB | psum | 1.9 | 1.2 | fledge --release, 1 thread | 34.7 |
| 100 | 1.56x | bench/modules/README.md: http: Client, interpreters: download throughput, MB/s | peak memory, MB | 142 (fledge interp) | 91 | php | 15 |
| 101 | 1.49x | bench/modules/README.md: zip: Interpreters: peak memory, MB | archive | 71.2 (fledge run) | 47.7 | python | 16 |
| 102 | 1.48x | bench/modules/README.md: collections: Compiled: peak memory, MB | set | 17.2 | 11.6 | rust | 9.3 |
| 103 | 1.47x | bench/modules/README.md: postgres: Interpreters: peak memory, MB | query | 53.1 (fledge interp) | 36.1 | php | 12 |
| 104 | 1.47x | bench/modules/README.md: image, interpreters: peak memory, MB | jpeg-write | 123.7 (fledge interp) | 84.3 | php | 16.4 |
| 105 | 1.46x | bench/modules/README.md: zip: Interpreters: peak memory, MB | compress | 150 (fledge interp) | 103 | ruby | 16 |
| 106 | 1.42x | bench/modules/README.md: llm: Interpreters: peak memory, MB | 2,000 requests | 27.8 (fledge interp) | 19.6 | python | 15 |
| 107 | 1.42x | bench/modules/README.md: http: Client, interpreters: download throughput, MB/s | 10 x 64 MB | 3732 (fledge interp) | 5287 | bun | 17 |
| 108 | 1.39x | bench/modules/README.md: collections: Interpreters: peak memory, MB | set | 21.9 (fledge interp) | 15.8 | luajit | 9.3 |
| 109 | 1.36x | bench/modules/README.md: image, interpreters: peak memory, MB | png-write | 158.8 (fledge interp) | 116.7 | python | 16.4 |
| 110 | 1.36x | bench/modules/README.md: unicode: Interpreters: peak memory, MB | nfc | 71.5 (fledge interp) | 52.7 | ruby | 15.6 |
| 111 | 1.34x | bench/modules/README.md: window: peak memory, MB | shapes | 6.3 | 4.7 | c | 31.4 |
| 112 | 1.33x | bench/modules/README.md: regex: Compiled: peak memory, MB | captures | 130.1 | 98 | c | 14.9 |
| 113 | 1.29x | README.md: Peak memory, Apple M3 Ultra | trees | 9.23 | 7.16 | C | 10 |
| 114 | 1.28x | bench/modules/README.md: json: Compiled: peak memory, MB | read | 33.4 | 26 | rust | 13.8 |
| 115 | 1.28x | bench/modules/README.md: regex: Interpreters: peak memory, MB | captures | 134.2 (fledge interp) | 105 | lua | 14.9 |
| 116 | 1.23x | bench/modules/README.md: image: peak memory, MB | png-write | 155 | 126 | rust image | 19.0 |
| 117 | 1.23x | bench/modules/README.md: process: Interpreters: peak memory, MB | capture | 60.4 (fledge interp) | 49.3 | php | 10.1 |
| 118 | 1.21x | bench/modules/README.md: regex: Compiled: peak memory, MB | ignorecase | 119 | 98 | c | 14.9 |
| 119 | 1.19x | bench/modules/README.md: collections: Compiled: peak memory, MB | heap | 6.3 | 5.3 | rust | 9.3 |
| 120 | 1.19x | bench/modules/README.md: json: Interpreters: peak memory, MB | parse | 73.2 (fledge interp) | 61.6 | bun | 13.8 |
| 121 | 1.18x | bench/modules/README.md: websocket: Compiled: peak memory, MB | 2,000 round trips of 100 KB | 6.5 | 5.5 | rust | 15 |
| 122 | 1.17x | bench/modules/README.md: vector: peak memory, MB | transform | 14.8 | 12.6 | c | 15.1 |
| 123 | 1.15x | bench/modules/README.md: window: peak memory, MB | sprites | 5.4 | 4.7 | c | 31.4 |
| 124 | 1.11x | bench/jobs/README.md: Peak memory, MB | ecs | 16.1 | 14.5 | fledge --release, 1 thread | 19.8 |
| 125 | 1.10x | README.md: Peak memory, Apple M3 Ultra | n-body, 5M steps | 1.23 | 1.12 | C | 10 |
| 126 | 1.09x | bench/modules/README.md: c, compiled: peak memory, MB | add | 1.2 | 1.1 | c | 9.1 |
| 127 | 1.09x | bench/modules/README.md: c, compiled: peak memory, MB | text | 1.2 | 1.1 | c | 9.1 |
| 128 | 1.09x | bench/modules/README.md: random: Compiled: peak memory, MB | floats | 1.2 | 1.1 | c | 11.4 |
| 129 | 1.09x | bench/modules/README.md: random: Compiled: peak memory, MB | ints | 1.2 | 1.1 | c | 11.4 |
| 130 | 1.09x | bench/modules/README.md: terminal: peak memory, MB | style | 1.2 | 1.1 | c | 13.5 |
| 131 | 1.09x | bench/modules/README.md: terminal: peak memory, MB | progress | 1.2 | 1.1 | c | 13.5 |
| 132 | 1.08x | bench/modules/README.md: points (value structs): Compiled: peak memory, MB | points | 34.3 | 31.7 | c, c++ | 31.8 |
| 133 | 1.07x | bench/modules/README.md: crypto: Compiled: peak memory, MB | sign | 1.47 | 1.38 | c | 11 |
| 134 | 1.06x | README.md: Peak memory, Apple M3 Ultra | fib(42) | 1.19 | 1.12 | C | 10 |
| 135 | 1.06x | bench/modules/README.md: config: Interpreters: peak memory, MB | env | 43.6 (fledge interp) | 41.3 | luajit | 9.4 |
| 136 | 1.04x | README.md: Peak memory, Apple M3 Ultra | pipeline | 21.1 | 20.2 | C | 10 |
| 137 | 1.04x | README.md: Peak memory, Apple M3 Ultra | collatz, 5M | 1.19 | 1.14 | Zero | 10 |
| 138 | 1.04x | bench/modules/README.md: websocket: Compiled: peak memory, MB | 20,000 round trips of 100 B | 2.4 | 2.3 | fledge | 15 |
| 139 | 1.04x | bench/modules/README.md: regex: Interpreters: peak memory, MB | ignorecase | 123.1 (fledge interp) | 118.3 | ruby | 14.9 |

## Size of the program or source (112 rows)

| # | gap | table | row | Fledge | best | best is | load |
|---:|---:|---|---|---:|---:|---|---:|
| 1 | 10.49x | bench/modules/README.md: llm: Compiled: size | binary, KB | 367 | 35 | c | 15 |
| 2 | 7.06x | bench/modules/README.md: mail: Compiled: size | binary, KB | 233 | 33 | c | 12 |
| 3 | 5.54x | README.md: Fledge vs Zero 0.3.4: program size | fib(42) | 181 | 32.7 | C | 24-34 |
| 4 | 5.03x | README.md: Fledge vs Zero 0.3.4: program size | collatz, 5M | 164 | 32.6 | C | 24-34 |
| 5 | 3.41x | README.md: Build time of bench/big (minidb, 3,000 lines) | optimised build after a change in one file | 344 | 101 | C | 10 |
| 6 | 3.21x | bench/modules/README.md: regex: Compiled: size of the program, KB | replace | 106 | 33 | c | 14.9 |
| 7 | 3.18x | bench/modules/README.md: regex: Compiled: size of the program, KB | ips | 105 | 33 | c | 14.9 |
| 8 | 3.09x | bench/modules/README.md: regex: Compiled: size of the program, KB | captures | 105 | 34 | c | 14.9 |
| 9 | 3.09x | bench/modules/README.md: regex: Compiled: size of the program, KB | ignorecase | 105 | 34 | c | 14.9 |
| 10 | 3.00x | bench/modules/README.md: zip: Interpreters: source lines | decompress | 6 | 2 | php | 16 |
| 11 | 2.73x | bench/modules/README.md: postgres: Compiled: size of the program, KB | lookup | 90 | 33 | c | 12 |
| 12 | 2.70x | bench/modules/README.md: sqlite: Compiled: size of the program, KB | query | 89 | 33 | c | 14 |
| 13 | 2.68x | bench/modules/README.md: sqlite: Compiled: size of the program, KB | insert | 91 | 34 | c | 14 |
| 14 | 2.65x | bench/modules/README.md: postgres: Compiled: size of the program, KB | insert | 90 | 34 | c | 12 |
| 15 | 2.65x | bench/modules/README.md: postgres: Compiled: size of the program, KB | query | 90 | 34 | c | 12 |
| 16 | 2.49x | bench/modules/README.md: collections: Compiled: size of the program, KB | counter | 87 | 35 | c++ | 9.3 |
| 17 | 2.41x | README.md: Build time of bench/big (minidb, 3,000 lines) | optimised build | 400 | 166 | C | 10 |
| 18 | 2.33x | bench/modules/README.md: zip: Interpreters: source lines | compress | 7 | 3 | php | 16 |
| 19 | 2.21x | bench/modules/README.md: sqlite: Compiled: size of the program, KB | lookup | 73 | 33 | c | 14 |
| 20 | 2.20x | bench/modules/README.md: postgres: Interpreters: source lines | lookup | 11 | 5 | php | 12 |
| 21 | 2.20x | README.md: Size of the built program, Apple M3 Ultra | trees | 72 | 32.8 | C | 10 |
| 22 | 2.15x | bench/modules/README.md: terminal: size of the program, KB | term | 71 | 33 | c | 13.5 |
| 23 | 2.15x | bench/modules/README.md: zip: Compiled: size of the program, KB | decompress | 71 | 33 | c | 16 |
| 24 | 2.13x | README.md: Size of the built program, Apple M3 Ultra | sort | 70 | 32.9 | C | 10 |
| 25 | 2.12x | bench/modules/README.md: encoding: Compiled: size of the program, KB | base64 | 70 | 33 | c | 13.8 |
| 26 | 2.12x | bench/modules/README.md: encoding: Compiled: size of the program, KB | hex | 70 | 33 | c | 13.8 |
| 27 | 2.12x | bench/modules/README.md: time: Compiled: size of the program, KB | parse | 70 | 33 | c | 14.6 |
| 28 | 2.12x | bench/modules/README.md: window: size of the program, KB | draw | 70 | 33 | c | 31.4 |
| 29 | 2.12x | bench/modules/README.md: fs: Compiled: size of the program, KB | walk | 70 | 33 | c | 17.1 |
| 30 | 2.12x | bench/modules/README.md: collections: Compiled: size of the program, KB | sorted_map | 70 | 33 | c++ | 9.3 |
| 31 | 2.12x | bench/modules/README.md: zip: Compiled: size of the program, KB | archive | 72 | 34 | c | 16 |
| 32 | 2.10x | README.md: Size of the built program, Apple M3 Ultra | text | 69 | 32.9 | C | 10 |
| 33 | 2.09x | README.md: Size of the built program, Apple M3 Ultra | words | 69 | 33 | C | 10 |
| 34 | 2.09x | bench/modules/README.md: vector: size of the program, KB | vec | 69 | 33 | c | 15.1 |
| 35 | 2.09x | bench/modules/README.md: zip: Compiled: size of the program, KB | compress | 71 | 34 | c | 16 |
| 36 | 2.00x | bench/modules/README.md: crypto: Interpreters: source lines | hash | 12 | 6 | php | 11 |
| 37 | 2.00x | bench/flagship/README.md: logscope binary size | as built | 583 | 292 | Fledge fast | 26 |
| 38 | 1.96x | bench/flagship/README.md: logscope binary size | stripped | 527 | 269 | Fledge fast | 26 |
| 39 | 1.83x | bench/modules/README.md: sqlite: Interpreters: source lines | lookup | 11 | 6 | python, node | 14 |
| 40 | 1.71x | bench/modules/README.md: crypto: Interpreters: source lines | password | 12 | 7 | php | 11 |
| 41 | 1.65x | bench/modules/README.md: config: Compiled: size of the program, KB | toml | 206 | 125 | fledge | 9.4 |
| 42 | 1.64x | bench/modules/README.md: json: Compiled: size of the program, KB | write | 148 | 90 | fledge | 13.8 |
| 43 | 1.64x | bench/modules/README.md: crypto: Compiled: size of the program, KB | hash | 54 | 33 | c | 11 |
| 44 | 1.62x | bench/modules/README.md: postgres: Interpreters: source lines | insert | 13 | 8 | php | 12 |
| 45 | 1.62x | README.md: Size of the built program, Apple M3 Ultra | pipeline | 53 | 32.7 | C | 10 |
| 46 | 1.61x | bench/modules/README.md: audio: size of the program, KB | snd | 53 | 33 | c | 20.6 |
| 47 | 1.61x | bench/modules/README.md: crypto: Compiled: size of the program, KB | password | 53 | 33 | c | 11 |
| 48 | 1.61x | bench/modules/README.md: crypto: Compiled: size of the program, KB | sign | 53 | 33 | c | 11 |
| 49 | 1.60x | README.md: Size of the built program, Apple M3 Ultra | n-body, 5M steps | 52 | 32.6 | C | 10 |
| 50 | 1.59x | README.md: Size of the built program, Apple M3 Ultra | fib(42) | 52 | 32.7 | C, ASM ARM, ASM ARM opt | 10 |
| 51 | 1.59x | README.md: Size of the built program, Apple M3 Ultra | sieve, 50M | 52 | 32.7 | C | 10 |
| 52 | 1.59x | README.md: Size of the built program, Apple M3 Ultra | matrix multiply, 800x800 | 52 | 32.7 | C | 10 |
| 53 | 1.59x | bench/modules/README.md: crypto: Compiled: size of the program, KB | encrypt | 54 | 34 | c | 11 |
| 54 | 1.58x | bench/modules/README.md: c, compiled: size of the program, KB | calls | 52 | 33 | c | 9.1 |
| 55 | 1.58x | bench/modules/README.md: random: Compiled: size of the program, KB | shuffle | 52 | 33 | c | 11.4 |
| 56 | 1.58x | bench/modules/README.md: encoding: Compiled: size of the program, KB | numbers | 52 | 33 | c | 13.8 |
| 57 | 1.58x | bench/modules/README.md: time: Compiled: size of the program, KB | format | 52 | 33 | c | 14.6 |
| 58 | 1.56x | README.md: Size of the built program, Apple M3 Ultra | collatz, 5M | 51 | 32.7 | C, ASM ARM opt | 10 |
| 59 | 1.55x | bench/modules/README.md: math: Compiled: size of the program, KB | explog | 51 | 33 | c | 12.2 |
| 60 | 1.55x | bench/modules/README.md: math: Compiled: size of the program, KB | trig | 51 | 33 | c | 12.2 |
| 61 | 1.55x | bench/modules/README.md: random: Compiled: size of the program, KB | floats | 51 | 33 | c | 11.4 |
| 62 | 1.55x | bench/modules/README.md: random: Compiled: size of the program, KB | ints | 51 | 33 | c | 11.4 |
| 63 | 1.55x | bench/modules/README.md: time: Compiled: size of the program, KB | now | 51 | 33 | c | 14.6 |
| 64 | 1.55x | bench/modules/README.md: sqlite: Interpreters: source lines | query | 17 | 11 | php | 14 |
| 65 | 1.53x | bench/generics/README.md: Run time of generic code, seconds | binary search, `T: ord`, 2M calls on [long] and [f64] | 0.283 | 0.185 | C++ | 24 |
| 66 | 1.53x | bench/modules/README.md: collections: Compiled: size of the program, KB | deque | 52 | 34 | c++ | 9.3 |
| 67 | 1.53x | bench/modules/README.md: collections: Compiled: size of the program, KB | heap | 52 | 34 | c++ | 9.3 |
| 68 | 1.53x | bench/modules/README.md: collections: Compiled: size of the program, KB | set | 52 | 34 | c++ | 9.3 |
| 69 | 1.51x | bench/modules/README.md: collections: Compiled: size of the program, KB | lru | 53 | 35 | c++ | 9.3 |
| 70 | 1.50x | bench/modules/README.md: sqlite: Interpreters: source lines | insert | 15 | 10 | python, node | 14 |
| 71 | 1.50x | bench/modules/README.md: json: Compiled: size of the program, KB | parse | 108 | 72 | fledge | 13.8 |
| 72 | 1.47x | bench/modules/README.md: image, interpreters: size of the source | lines | 22 (fledge interp) | 15 | php | 16.4 |
| 73 | 1.46x | bench/modules/README.md: c, interpreters: size of the source, lines / tokens | lines | 19 | 13 | python | 9.1 |
| 74 | 1.45x | bench/modules/README.md: crypto: Interpreters: source lines | encrypt | 16 | 11 | php | 11 |
| 75 | 1.45x | bench/modules/README.md: sqlite: Interpreters: source tokens | lookup | 103 | 71 | python | 21 |
| 76 | 1.45x | bench/modules/README.md: json: Compiled: size of the program, KB | read | 129 | 89 | fledge | 13.8 |
| 77 | 1.44x | bench/modules/README.md: crypto: Interpreters: source lines | sign | 13 | 9 | node, ruby | 11 |
| 78 | 1.44x | bench/modules/README.md: window, interpreters: size of the source | lines | 36 (fledge interp) | 25 | python | 31.6 |
| 79 | 1.42x | bench/modules/README.md: postgres: Interpreters: source lines | query | 17 | 12 | php | 12 |
| 80 | 1.41x | bench/modules/README.md: sqlite: Interpreters: source tokens | query | 133 | 94 | python | 21 |
| 81 | 1.31x | bench/modules/README.md: zip: Interpreters: source lines | archive | 17 | 13 | python, php | 16 |
| 82 | 1.31x | bench/modules/README.md: vector: size of the source | lines | 64 | 49 | rust glam | 15.1 |
| 83 | 1.30x | bench/modules/README.md: sqlite: Interpreters: source tokens | insert | 178 | 137 | python | 21 |
| 84 | 1.29x | bench/modules/README.md: audio, interpreters: size of the source | lines | 31 (fledge interp) | 24 | python | 31.3 |
| 85 | 1.24x | bench/modules/README.md: zip: Interpreters: source tokens | decompress | 47 | 38 | php | 23 |
| 86 | 1.23x | bench/modules/README.md: fs: Compiled: size of the program, KB | copy | 90 | 73 | fledge | 17.1 |
| 87 | 1.23x | bench/modules/README.md: terminal, interpreters: size of the source | lines | 16 (fledge interp) | 13 | python, node, lua | 22.4 |
| 88 | 1.22x | bench/modules/README.md: crypto: Interpreters: source tokens | sign | 94 | 77 | ruby | 19 |
| 89 | 1.22x | bench/shaders/real/README.md: Results: source, lines | cloth | 100 | 82 | slang | 10 |
| 90 | 1.21x | bench/jobs/README.md: Size of the source: tokens | ecs | 334 | 276 | rust rayon, systems in turn | 19.8 |
| 91 | 1.18x | bench/modules/README.md: http: Server, compiled: size | binary, KB | 235 | 200 | c | 17 |
| 92 | 1.15x | bench/modules/README.md: websocket: Compiled: run time, seconds | 2,000 round trips of 100 KB | 0.172 | 0.15 | rust | 15 |
| 93 | 1.14x | bench/modules/README.md: websocket: Compiled: size | binary, KB | 251 | 220 | fledge | 15 |
| 94 | 1.12x | bench/modules/README.md: c, interpreters: size of the source, lines / tokens | tokens | 120 | 107 | ruby | 9.1 |
| 95 | 1.12x | bench/modules/README.md: c, compiled: size of the source, lines / tokens | lines | 19 | 17 | c | 9.1 |
| 96 | 1.11x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | bloom_down | 706 | 637 | slang | 10 |
| 97 | 1.10x | bench/modules/README.md: zip: Interpreters: source tokens | archive | 150 | 136 | python | 23 |
| 98 | 1.10x | bench/modules/README.md: jobs: Compiled: size | binary, KB | 180 | 164 | fledge | 11 |
| 99 | 1.09x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | rcas | 692 | 632 | slang | 10 |
| 100 | 1.09x | bench/shaders/real/README.md: Results: source, lines | bloom_down | 47 | 43 | slang | 10 |
| 101 | 1.09x | bench/modules/README.md: postgres: Interpreters: source tokens | lookup | 108 | 99 | php | 20 |
| 102 | 1.09x | bench/shaders/real/README.md: Results: source, lines | tonemap | 84 | 77 | slang | 10 |
| 103 | 1.09x | bench/shaders/real/README.md: Results: source, lines | nbody | 48 | 44 | slang | 10 |
| 104 | 1.09x | bench/shaders/real/README.md: Results: source, lines | cas | 49 | 45 | slang | 10 |
| 105 | 1.08x | bench/modules/README.md: crypto: Interpreters: source tokens | hash | 70 | 65 | python | 19 |
| 106 | 1.07x | bench/shaders/real/README.md: Results: source, lines | easu | 138 | 129 | slang | 10 |
| 107 | 1.06x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | gltf_pbr | 1774 | 1676 | slang | 10 |
| 108 | 1.05x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | tonemap | 1005 | 959 | slang | 10 |
| 109 | 1.04x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | cas | 669 | 641 | slang | 10 |
| 110 | 1.04x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | easu | 2280 | 2187 | rust-gpu | 10 |
| 111 | 1.04x | bench/shaders/real/README.md: Results: source, tokens (o200k_base) | shadow | 523 | 504 | slang | 10 |
| 112 | 1.03x | bench/modules/README.md: image, interpreters: size of the source | tokens | 264 (fledge interp) | 256 | python | 16.4 |

