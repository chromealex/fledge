# Benchmarks of the standard modules

Each module has a folder here with 2–4 typical workloads, written in Fledge, Rust (a Cargo project of its own,
built with `--release`), C where natural, and Python for reference. `bench.py` in the folder builds and runs them,
checks that all print the same, and prints the tables below. Shared code: `common.py`.

```
python3 bench/run.py --modules          # all modules
python3 bench/run.py --modules c 7      # one module, median of 7 runs
```

Columns: `fledge --release` is `fledge build --release`, `fledge` is `fledge build`, `fledge run` compiles in
memory and runs (its time includes compiling). 🟢 best in row, 🔴 worst in row; values within 3% (or within
run-to-run noise) of each other count as a tie. Run benchmarks when `uptime` shows a load below ~16.

## c

Call overhead of a trivial C function. `add`: `s = add(s, i)` with `int64_t add(int64_t, int64_t)`, 300M times.
`text`: a 13-byte text to `int64_t text_len(const char *)`, 50M times. add.c is compiled on its own, so no
version can inline it. Fledge copies a text for C, because C wants a zero byte at its end (on the stack below 64
bytes); C passes its pointer; Rust makes a `CString` per call; Python uses ctypes, with fewer calls, scaled up.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, load about 13 (other agents); median of 5 runs.
rustc 1.99.1, Apple clang 17.0.0, Python 3.10.
### Run time, seconds

<!-- chart: c-run-time unit=" s" title="c: Run time" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Run time](../charts/c-run-time.svg)

| | fledge --release | fledge | fledge run | c | rust | python |
|---|---:|---:|---:|---:|---:|---:|
| add, 300M calls | 🟢 **0.259** | 🟢 **0.261** | 0.349 | 🟢 **0.262** | 🟢 **0.263** | 🔴 116 |
| text, 50M calls | 🟢 **0.284** | 0.64 | 0.678 | 🟢 **0.282** | 1.64 | 🔴 10.4 |

### Time per call, nanoseconds (the loop included)

<!-- chart: c-per-call unit=" ns" title="c: Time per call" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Time per call](../charts/c-per-call.svg)

| | fledge --release | fledge | fledge run | c | rust | python |
|---|---:|---:|---:|---:|---:|---:|
| add | 🟢 **0.86** | 🟢 **0.87** | 1.16 | 🟢 **0.87** | 🟢 **0.88** | 🔴 385.69 |
| text | 🟢 **5.68** | 12.79 | 13.57 | 🟢 **5.65** | 32.83 | 🔴 207.20 |

### Peak memory, MB

<!-- chart: c-memory unit=" MB" title="c: Peak memory" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Peak memory](../charts/c-memory.svg)

| | fledge --release | fledge | fledge run | c | rust | python |
|---|---:|---:|---:|---:|---:|---:|
| add | 🟢 **1.2** | 🟢 **1.2** | 4.5 | 🟢 **1.2** | 1.4 | 🔴 9.6 |
| text | 🟢 **1.2** | 🟢 **1.2** | 4.5 | 🟢 **1.2** | 2.2 | 🔴 9.4 |

### Size of the program, KB

<!-- chart: c-size unit=" KB" title="c: Size of the program" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Size of the program](../charts/c-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| calls | 51 | 126 | 🟢 **33** | 🔴 444 |

### Size of the source: lines / tokens

<!-- chart: c-source unit="" title="c: Size of the source" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![c: Size of the source](../charts/c-source.svg)

| | fledge --release | c | rust | python |
|---|---:|---:|---:|---:|
| lines | 19 | 17 | 🔴 22 | 🟢 **13** |
| tokens | 🟢 **120** | 172 | 🔴 221 | 143 |

A call from Fledge costs what it costs from C and Rust: about 1 ns, in a loop that waits for each result.
`fledge build` and `fledge run` call a runtime function to copy each text; `fledge --release` copies it inline.

## regex

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 12.5; median of 5 runs. A 100 MB web server log (gen.py). C is PCRE2 with its JIT; Rust the regex crate; Python re. ips: count IPv4 addresses with \b; captures: sum a group over 5xx lines; replace: mask e-mails; ignorecase: count (?i)timeout|refused.

Fledge passes the text to C once per call (a copy with a zero byte), and builds a `regex.Match` for each match;
the engine alone (std/regex.c, called from C) takes captures 0.15, ignorecase 0.08, ips 0.10, replace 0.17 s. Rust and PCRE2 find literals
inside the pattern (`@example.com`) with SIMD, which this engine does only for prefixes. url and html have
no benchmark: they work on short texts.

### Run time, seconds

<!-- chart: regex-time unit=" s" title="regex: run time" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 12.5; median of 5 runs" -->
![regex: run time](../charts/regex-time.svg)

| | fledge --release | fledge | rust | c | python |
|---|---:|---:|---:|---:|---:|
| captures | 🔴 0.2 | 🔴 0.197 | 0.052 | 🟢 **0.0364** | 0.156 |
| ignorecase | 0.116 | 0.117 | 🟢 **0.0402** | 0.0697 | 🔴 1.67 |
| ips | 0.154 | 0.154 | 🟢 **0.103** | 0.144 | 🔴 1.25 |
| replace | 0.221 | 0.223 | 🟢 **0.0865** | 0.155 | 🔴 2.28 |

### Peak memory, MB

<!-- chart: regex-memory unit=" MB" title="regex: peak memory" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 12.5; median of 5 runs" -->
![regex: peak memory](../charts/regex-memory.svg)

| | fledge --release | fledge | rust | c | python |
|---|---:|---:|---:|---:|---:|
| captures | 🔴 226.6 | 🔴 226.6 | 🟢 **99.5** | 🟢 **98.1** | 202.5 |
| ignorecase | 🔴 215.5 | 🔴 215.6 | 🟢 **99.1** | 🟢 **98.1** | 🔴 213.1 |
| ips | 🔴 303.5 | 🔴 303.5 | 🟢 **99.5** | 🟢 **98.1** | 253.5 |
| replace | 🔴 414.5 | 🔴 414.6 | 🟢 **189.6** | 🟢 **188.5** | 344.2 |

### Size of the program, KB

<!-- chart: regex-size unit=" KB" title="regex: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 12.5; median of 5 runs" -->
![regex: program size](../charts/regex-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| captures | 87 | 160 | 🔴 1731 | 🟢 **34** |
| ignorecase | 86 | 160 | 🔴 1730 | 🟢 **34** |
| ips | 86 | 160 | 🔴 1729 | 🟢 **33** |
| replace | 87 | 160 | 🔴 1732 | 🟢 **33** |

### Size of the source: lines / tokens

| | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| captures | 10 / 99 | 12 / 165 | 35 / 332 | 7 / 82 |
| ignorecase | 5 / 49 | 7 / 109 | 33 / 290 | 3 / 49 |
| ips | 5 / 89 | 7 / 140 | 33 / 330 | 3 / 80 |
| replace | 5 / 58 | 7 / 116 | 30 / 300 | 3 / 56 |


## csv

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.1; median of 5 runs. A table of 1M rows, 50 MB (gen.py), some fields quoted. Rust: the csv crate (with serde for read); Python: csv. read: into structs; parse: into rows of texts; write: 1M rows to text; stream: a file row by row.

csv.read into structs needs `csv.read(Row, text)`, which waits for the code that json.read makes
(claude/modules-io); until then it has no Fledge column. stream: Fledge keeps the memory of every row, because
the reader is changed in the loop and the compiler does not free what it may still hold.

### Run time, seconds

<!-- chart: csv-time unit=" s" title="csv: run time" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.1; median of 5 runs" -->
![csv: run time](../charts/csv-time.svg)

| | fledge --release | fledge | rust | python |
|---|---:|---:|---:|---:|
| parse | 🟢 **0.121** | 0.171 | 0.26 | 🔴 2.12 |
| read | – | – | 🟢 **0.323** | 🔴 2.47 |
| stream | 🟢 **0.145** | 0.201 | 0.199 | 🔴 0.686 |
| write | 🟢 **0.122** | 0.226 | 0.145 | 🔴 0.636 |

### Peak memory, MB

<!-- chart: csv-memory unit=" MB" title="csv: peak memory" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.1; median of 5 runs" -->
![csv: peak memory](../charts/csv-memory.svg)

| | fledge --release | fledge | rust | python |
|---|---:|---:|---:|---:|
| parse | 272.7 | 271.8 | 🟢 **259.6** | 🔴 525.5 |
| read | – | – | 🟢 **268.4** | 🔴 494.5 |
| stream | 🔴 326.9 | 🔴 326.9 | 🟢 **2.2** | 10.3 |
| write | 255.2 | 🔴 269.7 | 🟢 **31.0** | 76.7 |

### Size of the program, KB

<!-- chart: csv-size unit=" KB" title="csv: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.1; median of 5 runs" -->
![csv: program size](../charts/csv-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **54** | 143 | 🔴 467 |
| read | – | – | 503 |
| stream | 🟢 **53** | 143 | 🔴 466 |
| write | 🟢 **52** | 144 | 🔴 463 |

### Size of the source: lines / tokens

| | fledge | rust | python |
|---|---:|---:|---:|
| parse | 5 / 66 | 8 / 169 | 4 / 65 |
| read | – | 21 / 252 | 15 / 177 |
| stream | 16 / 98 | 11 / 135 | 9 / 71 |
| write | 10 / 151 | 13 / 216 | 9 / 163 |

## http

Servers: `GET /` answers `Hello, World!`, `GET /items?n=10` a JSON array of 10 objects built by the handler.
Load from wrk on the same machine. Fledge, C and Rust use 4 threads (`FLEDGE_HTTP_THREADS=4`; C is the same
engine, std/http.c, with handlers written in C; Rust is axum on tokio). Node, Bun and Python (asyncio) have one
thread; PHP is one process with `stream_select` (`php -S` closes every connection and managed about 100
requests/s); Ruby has a thread per connection. Lua has no sockets in its standard library, and
`fledge run --interpret` cannot give a Fledge function to C, so these are n/a. On this machine the compiled
servers all reach the limit of wrk (about 130,000 requests/s), so they tie on requests; latency shows more.
Memory: resident size after the load. Client: 10 downloads of 64 MB from a local Node server; `c` is the curl
command, Python urllib, Ruby Net::HTTP, PHP the curl extension, Node and Bun `fetch`. Fledge keeps every body it
read until the program ends (loops do not free data above 4 KB), hence the peak memory.

Apple M3 Ultra, macOS 15.6, 2026-12-18, load about 16 (other agents). Servers: 4 threads where they have threads; load from wrk, 4 threads, 64 connections, 5 s per run, best of 3. Downloads: 10 x 64 MB from a local Node server, best of 3.

### Server, compiled: requests per second

<!-- chart: http-compiled-rps unit="/s" higher title="http server (compiled): requests per second" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http server (compiled): requests per second](../charts/http-compiled-rps.svg)

<!-- higher is better -->
| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| hello | 🟢 **133,931** | 🔴 129,670 | 🟢 **132,312** | 🟢 **132,253** |
| JSON, 10 items | 🔴 123,036 | 127,650 | 🔴 125,080 | 🟢 **132,177** |

### Server, compiled: latency under load, ms

<!-- chart: http-compiled-latency unit=" ms" title="http server (compiled): latency" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http server (compiled): latency](../charts/http-compiled-latency.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| hello p50 | 🟢 **0.44** | 🔴 0.46 | 🟢 **0.45** | 🟢 **0.45** |
| hello p99 | 🔴 0.78 | 🔴 0.78 | 🟢 **0.66** | 🟢 **0.68** |
| JSON p50 | 0.47 | 0.47 | 0.46 | 0.46 |
| JSON p99 | 0.90 | 🟢 **0.68** | 🔴 1.11 | 0.79 |

### Server, compiled: memory after the load, MB

<!-- chart: http-compiled-memory unit=" MB" title="http server (compiled): memory" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http server (compiled): memory](../charts/http-compiled-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| memory, MB | 🟢 **4.7** | 🟢 **4.7** | 🔴 14.4 | 5.0 |

### Server, compiled: size

<!-- chart: http-compiled-size unit="" title="http server (compiled): size" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http server (compiled): size](../charts/http-compiled-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| binary, KB | 🟢 **89** | 163 | 🔴 1067 | 161 |
| source: lines / tokens | 27 / 249 | 27 / 249 | 27 / 405 | 49 / 660 |

### Server, interpreters: requests per second

<!-- chart: http-interpreters-rps unit="/s" higher title="http server (interpreters): requests per second" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http server (interpreters): requests per second](../charts/http-interpreters-rps.svg)

<!-- higher is better -->
| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello | 🟢 **134,514** | n/a | 64,913 | 64,656 | 100,847 | 116,679 | 🔴 35,102 | n/a | n/a |
| JSON, 10 items | 🟢 **129,320** | n/a | 36,020 | 55,191 | 81,836 | 88,890 | 🔴 15,900 | n/a | n/a |

### Server, interpreters: latency under load, ms

<!-- chart: http-interpreters-latency unit=" ms" title="http server (interpreters): latency" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http server (interpreters): latency](../charts/http-interpreters-latency.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello p50 | 🟢 **0.44** | n/a | 0.95 | 0.93 | 0.62 | 0.52 | 🔴 1.74 | n/a | n/a |
| hello p99 | 🟢 **0.94** | n/a | 1.46 | 1.90 | 1.25 | 1.09 | 🔴 5.27 | n/a | n/a |
| JSON p50 | 🟢 **0.43** | n/a | 1.69 | 1.09 | 0.74 | 0.70 | 🔴 3.64 | n/a | n/a |
| JSON p99 | 🟢 **0.88** | n/a | 2.54 | 2.08 | 1.50 | 1.41 | 🔴 21.53 | n/a | n/a |

### Server, interpreters: memory after the load, MB

<!-- chart: http-interpreters-memory unit=" MB" title="http server (interpreters): memory" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http server (interpreters): memory](../charts/http-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| memory, MB | 🟢 **9.5** | n/a | 21.6 | 🔴 138.5 | 53.1 | 23.7 | 23.5 | n/a | n/a |

### Server, interpreters: size

<!-- chart: http-interpreters-size unit="" title="http server (interpreters): size" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http server (interpreters): size](../charts/http-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 27 / 249 | n/a | 23 / 352 | 20 / 310 | 13 / 160 | 49 / 635 | 26 / 282 | n/a | n/a |

### Client, compiled: download throughput, MB/s

<!-- chart: http-compiled-download unit=" MB/s" higher title="http client (compiled): download" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http client (compiled): download](../charts/http-compiled-download.svg)

<!-- higher is better -->
| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 10 x 64 MB | 🟢 **3,345** | 3,212 | 🔴 2,338 | 2,937 |

<!-- chart: http-compiled-download-memory unit=" MB" title="http client (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http client (compiled): peak memory](../charts/http-compiled-download-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| peak memory, MB | 🔴 716 | 🔴 715 | 195 | 🟢 **5** |

### Client, interpreters: download throughput, MB/s

<!-- chart: http-interpreters-download unit=" MB/s" higher title="http client (interpreters): download" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http client (interpreters): download](../charts/http-interpreters-download.svg)

<!-- higher is better -->
| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 x 64 MB | 3,054 | 🟢 **3,174** | 2,833 | 957 | 2,856 | 2,360 | 🔴 875 | n/a | n/a |

<!-- chart: http-interpreters-download-memory unit=" MB" title="http client (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 16" -->
![http client (interpreters): peak memory](../charts/http-interpreters-download-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| peak memory, MB | 🔴 719 | 🔴 717 | 189 | 🔴 732 | 248 | 🟢 **91** | 334 | n/a | n/a |

## jobs

N tasks, due after 0 to 99 ms, on one scheduler; then wait for all. Rust: tokio timers on one thread. Python:
asyncio `call_later`. Node and Bun: `setTimeout`.

Apple M3 Ultra, macOS 15.6, 2026-12-18, load about 17 (other agents); median of 3 runs. PHP, Ruby, Lua and LuaJIT have no timer scheduler in their standard libraries; the interpreter of Fledge cannot give functions to C yet. The floor is 0.1 s, when the last tasks are due.

### Compiled: run time, seconds

<!-- chart: jobs-compiled-time unit=" s" title="jobs (compiled): run time" caption="Apple M3 Ultra, 2026-12-18, load 17" -->
![jobs (compiled): run time](../charts/jobs-compiled-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| 100,000 tasks | 🟢 **0.122** | 🟢 **0.122** | 🔴 0.166 |
| 1,000,000 tasks | 🟢 **0.809** | 0.835 | 🔴 0.880 |

### Compiled: peak memory, MB

<!-- chart: jobs-compiled-memory unit=" MB" title="jobs (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 17" -->
![jobs (compiled): peak memory](../charts/jobs-compiled-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| 100,000 tasks | 🟢 **5.3** | 🟢 **5.2** | 🔴 34.1 |
| 1,000,000 tasks | 🟢 **7.2** | 9.6 | 🔴 334.2 |

### Compiled: size

<!-- chart: jobs-compiled-size unit="" title="jobs (compiled): size" caption="Apple M3 Ultra, 2026-12-18, load 17" -->
![jobs (compiled): size](../charts/jobs-compiled-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| binary, KB | 🟢 **52** | 127 | 🔴 479 |
| source: lines / tokens | 11 / 61 | 11 / 61 | 15 / 167 |

### Interpreters: run time, seconds

<!-- chart: jobs-interpreters-time unit=" s" title="jobs (interpreters): run time" caption="Apple M3 Ultra, 2026-12-18, load 17" -->
![jobs (interpreters): run time](../charts/jobs-interpreters-time.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 100,000 tasks | 🟢 **0.122** | n/a | 🔴 0.387 | 0.192 | 🟢 **0.123** | n/a | n/a | n/a | n/a |
| 1,000,000 tasks | 0.892 | n/a | 🔴 4.555 | 🟢 **0.424** | 0.813 | n/a | n/a | n/a | n/a |

### Interpreters: peak memory, MB

<!-- chart: jobs-interpreters-memory unit=" MB" title="jobs (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 17" -->
![jobs (interpreters): peak memory](../charts/jobs-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 100,000 tasks | 🟢 **8.8** | n/a | 38.5 | 🔴 75.1 | 46.5 | n/a | n/a | n/a | n/a |
| 1,000,000 tasks | 🟢 **10.5** | n/a | 241.9 | 🔴 282.0 | 237.6 | n/a | n/a | n/a | n/a |

### Interpreters: size

<!-- chart: jobs-interpreters-size unit="" title="jobs (interpreters): size" caption="Apple M3 Ultra, 2026-12-18, load 17" -->
![jobs (interpreters): size](../charts/jobs-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 11 / 61 | n/a | 13 / 101 | 3 / 64 | 3 / 64 | n/a | n/a | n/a | n/a |

## websocket

Round trips to an echo server in the same program: send a text message, wait for the echo. Rust: tungstenite with a
thread per connection, as Fledge. Bun: `Bun.serve` and `WebSocket`.

Apple M3 Ultra, macOS 15.6, 2026-12-18, load about 19 (other agents); median of 3 runs. Only Bun of the interpreters has a websocket server in its standard library; the interpreter of Fledge cannot give functions to C yet.

### Compiled: run time, seconds

<!-- chart: websocket-compiled-time unit=" s" title="websocket (compiled): run time" caption="Apple M3 Ultra, 2026-12-18, load 19" -->
![websocket (compiled): run time](../charts/websocket-compiled-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| 20,000 round trips of 100 B | 🔴 0.402 | 🔴 0.410 | 🟢 **0.372** |
| 2,000 round trips of 100 KB | 🟢 **0.154** | 🟢 **0.158** | 🔴 0.160 |

### Compiled: peak memory, MB

<!-- chart: websocket-compiled-memory unit=" MB" title="websocket (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 19" -->
![websocket (compiled): peak memory](../charts/websocket-compiled-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| 20,000 round trips of 100 B | 🟢 **2.2** | 2.3 | 🔴 2.6 |
| 2,000 round trips of 100 KB | 🔴 6.0 | 🔴 5.9 | 🟢 **5.6** |

### Compiled: size

<!-- chart: websocket-compiled-size unit="" title="websocket (compiled): size" caption="Apple M3 Ultra, 2026-12-18, load 19" -->
![websocket (compiled): size](../charts/websocket-compiled-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| binary, KB | 🟢 **71** | 145 | 🔴 619 |
| source: lines / tokens | 21 / 188 | 21 / 188 | 35 / 385 |

### Interpreters: run time, seconds

<!-- chart: websocket-interpreters-time unit=" s" title="websocket (interpreters): run time" caption="Apple M3 Ultra, 2026-12-18, load 19" -->
![websocket (interpreters): run time](../charts/websocket-interpreters-time.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 20,000 round trips of 100 B | 🟢 **0.393** | n/a | n/a | n/a | 🔴 0.425 | n/a | n/a | n/a | n/a |
| 2,000 round trips of 100 KB | 🟢 **0.159** | n/a | n/a | n/a | 🔴 0.204 | n/a | n/a | n/a | n/a |

### Interpreters: peak memory, MB

<!-- chart: websocket-interpreters-memory unit=" MB" title="websocket (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 19" -->
![websocket (interpreters): peak memory](../charts/websocket-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 20,000 round trips of 100 B | 🟢 **6.8** | n/a | n/a | n/a | 🔴 38.7 | n/a | n/a | n/a | n/a |
| 2,000 round trips of 100 KB | 🟢 **11.6** | n/a | n/a | n/a | 🔴 53.7 | n/a | n/a | n/a | n/a |

### Interpreters: size

<!-- chart: websocket-interpreters-size unit="" title="websocket (interpreters): size" caption="Apple M3 Ultra, 2026-12-18, load 19" -->
![websocket (interpreters): size](../charts/websocket-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 21 / 188 | n/a | n/a | n/a | 11 / 218 | n/a | n/a | n/a | n/a |

## mail

N messages to a local SMTP server (bench/modules/mail/sink.mjs, Node), over one connection as each library does
it: Fledge and C with libcurl (a kept handle), Rust with lettre (pooled), Python smtplib, Ruby Net::SMTP.

Apple M3 Ultra, macOS 15.6, 2026-12-18, load about 18 (other agents); median of 3 runs. Node, Bun, PHP, Lua and LuaJIT have no SMTP client in their standard libraries.

### Compiled: run time, seconds

<!-- chart: mail-compiled-time unit=" s" title="mail (compiled): run time" caption="Apple M3 Ultra, 2026-12-18, load 18" -->
![mail (compiled): run time](../charts/mail-compiled-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 200 messages | 🔴 0.037 | 🟢 **0.035** | 🔴 0.037 | 🟢 **0.036** |
| 2,000 messages | 🟢 **0.253** | 🟢 **0.256** | 0.282 | 🔴 0.293 |

### Compiled: peak memory, MB

<!-- chart: mail-compiled-memory unit=" MB" title="mail (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 18" -->
![mail (compiled): peak memory](../charts/mail-compiled-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 200 messages | 🔴 8.1 | 🔴 8.1 | 🟢 **2.1** | 5.4 |
| 2,000 messages | 🔴 8.4 | 🔴 8.5 | 🟢 **2.3** | 5.6 |

### Compiled: size

<!-- chart: mail-compiled-size unit="" title="mail (compiled): size" caption="Apple M3 Ultra, 2026-12-18, load 18" -->
![mail (compiled): size](../charts/mail-compiled-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| binary, KB | 88 | 163 | 🔴 779 | 🟢 **33** |
| source: lines / tokens | 10 / 123 | 10 / 123 | 17 / 238 | 33 / 394 |

### Interpreters: run time, seconds

<!-- chart: mail-interpreters-time unit=" s" title="mail (interpreters): run time" caption="Apple M3 Ultra, 2026-12-18, load 18" -->
![mail (interpreters): run time](../charts/mail-interpreters-time.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 200 messages | 0.048 | 🟢 **0.036** | 0.192 | n/a | n/a | n/a | 🔴 0.233 | n/a | n/a |
| 2,000 messages | 0.313 | 🟢 **0.230** | 🔴 1.579 | n/a | n/a | n/a | 0.621 | n/a | n/a |

### Interpreters: peak memory, MB

<!-- chart: mail-interpreters-memory unit=" MB" title="mail (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 18" -->
![mail (interpreters): peak memory](../charts/mail-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 200 messages | 13.6 | 🟢 **10.2** | 21.9 | n/a | n/a | n/a | 🔴 27.5 | n/a | n/a |
| 2,000 messages | 13.3 | 🟢 **10.6** | 22.3 | n/a | n/a | n/a | 🔴 30.6 | n/a | n/a |

### Interpreters: size

<!-- chart: mail-interpreters-size unit="" title="mail (interpreters): size" caption="Apple M3 Ultra, 2026-12-18, load 18" -->
![mail (interpreters): size](../charts/mail-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 10 / 123 | 10 / 123 | 11 / 147 | n/a | n/a | n/a | 11 / 158 | n/a | n/a |
