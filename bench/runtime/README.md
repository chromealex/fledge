# Runtime: start-up and allocator

`python3 bench/runtime/bench.py 5` measures the start of a program that prints hello (also with `fledge run`, Node.js
and Python) and the allocator: each thread makes 20 million nodes, a struct, a text and an array, and keeps the newest
1000. Run it through `job --bench`.

Apple M3 Ultra, 28 cores, macOS, 24 December 2026, Fledge 1.0.0 (b5d280b6), a quiet machine; median of 5 runs. The load
of the allocator tables is that of the measurement itself. "New file" is the first start of a program just written,
most of it a check by macOS.

### Start-up: hello, milliseconds (median of 20)

<!-- chart: runtime-start unit=" ms" title="Start-up: hello, milliseconds (median of 20)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 6.8" -->
![Start-up: hello, milliseconds (median of 20)](../charts/runtime-start.svg)

| | Fledge --release | Fledge build | C | Rust | Go | Fledge run | Node.js | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| again | 2.26 | 1.95 | 🟢 **1.82** | 1.98 | 2.59 | 3.61 | 🔴 31.8 | 13.3 |
| new file | 🟢 **93.4** | 🟢 **93.7** | 🟢 **92.5** | 96 | 🔴 107 | – | – | – |

### Start-up: peak memory, MB

<!-- chart: runtime-start-memory unit=" MB" title="Start-up: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 6.8" -->
![Start-up: peak memory, MB](../charts/runtime-start-memory.svg)

| | Fledge --release | Fledge build | C | Rust | Go | Fledge run | Node.js | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| hello | 1.17 | 1.17 | 🟢 **1.12** | 1.31 | 3.98 | 5.12 | 🔴 33.8 | 10.1 |

### Allocator: 20M nodes per thread, seconds

<!-- chart: runtime-churn unit=" s" title="Allocator: 20M nodes per thread, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 45.3" -->
![Allocator: 20M nodes per thread, seconds](../charts/runtime-churn.svg)

| | Fledge --release | Fledge build | C | Rust | Go |
|---|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **0.606** | 0.84 | 🔴 2.43 | 1.98 | 0.782 |
| 2 threads | 🟢 **0.628** | 0.856 | 🔴 2.95 | 2.04 | 1 |
| 4 threads | 🟢 **0.635** | 0.876 | 🔴 4.93 | 2.1 | 1.75 |
| 8 threads | 🟢 **0.644** | 0.881 | 🔴 22.9 | 2.14 | 4.07 |
| 16 threads | 🟢 **0.647** | 0.888 | 🔴 49.4 | 2.17 | 7.21 |
| 28 threads | 🟢 **0.875** | 1.13 | 🔴 92.1 | 3.38 | 12 |

### Allocator: peak memory, MB

<!-- chart: runtime-churn-memory unit=" MB" title="Allocator: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 45.3" -->
![Allocator: peak memory, MB](../charts/runtime-churn-memory.svg)

| | Fledge --release | Fledge build | C | Rust | Go |
|---|---:|---:|---:|---:|---:|
| 1 thread | 🟢 **1.4** | 🟢 **1.4** | 1.7 | 1.9 | 🔴 11.6 |
| 2 threads | 2.4 | 2.5 | 🟢 **1.9** | 2.4 | 🔴 13.5 |
| 4 threads | 2.8 | 2.9 | 🟢 **2.6** | 3.8 | 🔴 14.2 |
| 8 threads | 🟢 **3.7** | 🟢 **3.8** | 4.0 | 5.0 | 🔴 19.1 |
| 16 threads | 🟢 **5.3** | 5.6 | 🟢 **5.2** | 6.0 | 🔴 37.2 |
| 28 threads | 🟢 **7.5** | 8.1 | 🟢 **7.7** | 10.7 | 🔴 92.4 |
