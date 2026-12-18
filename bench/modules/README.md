# Benchmarks of the standard modules

Each module has a folder here with 2–4 typical workloads, written in Fledge, Rust (a Cargo project of its own,
built with `--release`) and C where natural, and in languages that run from source: Python, PHP, JavaScript
(Node.js and Bun), Ruby and Lua (Lua and LuaJIT), each with its usual library for the task. `bench.py` in the
folder builds and runs them, checks that all print the same, and prints the tables below. Shared code: `common.py`.

Every module has two kinds of tables. Compiled: `fledge --release`, `fledge` (`fledge build`), Rust and C.
Interpreters: `fledge interp` (`fledge run --interpret`), `fledge run` (the JIT, for reference), Python, PHP,
Node.js, Bun, Lua, LuaJIT and Ruby. – means the language has no usual library for the task.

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
bytes); C passes its pointer; Rust makes a `CString` per call.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, median of 5 runs; other agents were running (load 14-19).
rustc 1.99.1, Apple clang 17.0.0; Python 3.15.2, PHP 8.6.1, Node.js 22.23, Bun 1.4.5, Ruby 4.0.10, Lua 5.5.1,
LuaJIT 2.1.

Run from source, through each language's own FFI: Python ctypes, PHP FFI, bun:ffi, Ruby Fiddle, the LuaJIT FFI;
Node.js and Lua have none (–). They make 10M and 5M calls; the time of a run with no calls (start-up, compiling) is
taken off.

### c, compiled: run time, seconds

<!-- chart: c-run-time unit=" s" title="c, compiled: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.2" -->
![c, compiled: run time, seconds](../charts/c-run-time.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| add, 300M calls | 0.263 | 0.263 | 0.264 | 0.264 |
| text, 50M calls | 0.304 | 0.756 | 🟢 **0.29** | 🔴 1.66 |

### c, compiled: time per call, nanoseconds (the loop included)

<!-- chart: c-per-call unit=" ns" title="c, compiled: time per call, nanoseconds (the loop included)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.2" -->
![c, compiled: time per call, nanoseconds (the loop included)](../charts/c-per-call.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| add | 0.88 | 0.88 | 0.88 | 0.88 |
| text | 6.08 | 15.12 | 🟢 **5.80** | 🔴 33.28 |

### c, compiled: peak memory, MB

<!-- chart: c-memory unit=" MB" title="c, compiled: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.2" -->
![c, compiled: peak memory, MB](../charts/c-memory.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| add | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 |
| text | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 🔴 2.2 |

### c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up)

<!-- chart: c-interp-per-call unit=" ns" title="c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.2" -->
![c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up)](../charts/c-interp-per-call.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| add | 31.3 | 1.2 | 348.2 | 63.8 | – | 10.2 | – | 🟢 **0.9** | 🔴 832.9 |
| text | 41.5 | 24.0 | 227.7 | 55.9 | – | 73.7 | – | 🟢 **5.7** | 🔴 1028.3 |

### c, interpreters: peak memory, MB

<!-- chart: c-interp-memory unit=" MB" title="c, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.2" -->
![c, interpreters: peak memory, MB](../charts/c-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| add | 5.0 | 5.8 | 11.5 | 23.5 | – | 🔴 28.4 | – | 🟢 **1.7** | 16.2 |
| text | 5.0 | 5.8 | 11.7 | 23.5 | – | 🔴 46.4 | – | 🟢 **1.7** | 18.1 |

### c, compiled: size of the program, KB

<!-- chart: c-size unit=" KB" title="c, compiled: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.2" -->
![c, compiled: size of the program, KB](../charts/c-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| calls | 144 | 144 | 🟢 **33** | 🔴 444 |

### c, compiled: size of the source, lines / tokens

<!-- chart: c-source unit="" title="c, compiled: size of the source, lines / tokens" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.2" -->
![c, compiled: size of the source, lines / tokens](../charts/c-source.svg)

| | fledge | c | rust |
|---|---:|---:|---:|
| lines | 19 | 🟢 **17** | 🔴 22 |
| tokens | 🟢 **120** | 172 | 🔴 221 |

### c, interpreters: size of the source, lines / tokens

<!-- chart: c-source-interp unit="" title="c, interpreters: size of the source, lines / tokens" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.2" -->
![c, interpreters: size of the source, lines / tokens](../charts/c-source-interp.svg)

| | fledge | python | php | bun | ruby | luajit |
|---|---:|---:|---:|---:|---:|---:|
| lines | 🔴 19 | 🟢 **13** | 15 | 15 | 16 | 16 |
| tokens | 120 | 143 | 163 | 🔴 192 | 🟢 **107** | 141 |

A call from Fledge costs what it costs from C and Rust: about 1 ns, in a loop that waits for each result.
`fledge build` and `fledge run` call a runtime function to copy each text; `fledge --release` copies it inline.

## regex

Fledge passes the text to C in place and builds a `regex.Match` for each match. ASM: the engine's prefilters
use hand-written vector code (src/runtime.c "simd"; NEON here, SSE2/AVX2 on x86-64): a literal prefix
(`status=5`) is found with a vector memmem, and a pattern whose first bytes are a small set (`(?i)timeout|refused`)
skips to places where the first three bytes are in the sets of their places (shufti on three bytes).
`fledge --release no-asm` is the same program with `FLEDGE_NO_ASM=1`: captures 0.180 -> 0.109 s, ignorecase
0.107 -> 0.044 s. What is left is not in such loops: Rust and PCRE2 find literals inside the pattern
(`@example.com`) and take groups with a one-pass or backtracking matcher, where this engine runs a Pike VM over each
match (half of captures). url and html have no benchmark: they work on short texts.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, best of 5 runs (`--min`); other agents were running (load 8).
rustc 1.99.1, Apple clang 17.0.0; Python 3.15.2, PHP 8.6.1, Node.js 22.23, Bun 1.4.5, Ruby 4.0.10, Lua 5.5.1,
LuaJIT 2.1.

A 100 MB web server log (gen.py). C is PCRE2 with its JIT; Rust the regex crate. ips: count IPv4 addresses with \b;
captures: sum a group over 5xx lines; replace: mask e-mails; ignorecase: count (?i)timeout|refused. Run from
source: Python re, PHP preg (PCRE2 with its JIT), JavaScript RegExp (Node.js and Bun), Ruby (Onigmo), Lua patterns.
Lua patterns have no `\b`, `{1,3}`, `|` or `(?i)`: ips uses frontiers (`%f[%w_]`), ignorecase lowers the text and
counts both words.

### Compiled: run time, seconds

<!-- chart: regex-time unit=" s" title="regex: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.2; best of 5 runs" -->
![regex: run time, compiled](../charts/regex-time.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| captures | 0.109 | 🔴 0.18 | 0.109 | 0.0497 | 🟢 **0.0338** |
| ignorecase | 0.0438 | 🔴 0.107 | 0.0439 | 🟢 **0.0384** | 0.0679 |
| ips | 0.117 | 🔴 0.136 | 0.12 | 🟢 **0.0983** | 🔴 0.136 |
| replace | 🔴 0.205 | 🔴 0.209 | 🔴 0.206 | 🟢 **0.0844** | 0.149 |

### Compiled: peak memory, MB

<!-- chart: regex-memory unit=" MB" title="regex: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.2; best of 5 runs" -->
![regex: peak memory, compiled](../charts/regex-memory.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| captures | 🔴 130.2 | 🔴 130.2 | 🔴 130.2 | 🟢 **99.1** | 🟢 **98.0** |
| ignorecase | 🔴 119.1 | 🔴 119.1 | 🔴 119.1 | 🟢 **99.0** | 🟢 **98.0** |
| ips | 🔴 207.0 | 🔴 207.0 | 🔴 206.9 | 🟢 **99.5** | 🟢 **98.0** |
| replace | 🔴 318.1 | 🔴 318.1 | 🔴 318.1 | 🟢 **189.5** | 🟢 **188.3** |

### Compiled: size of the program, KB

<!-- chart: regex-size unit=" KB" title="regex: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.2; best of 5 runs" -->
![regex: program size](../charts/regex-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| captures | 197 | 179 | 🔴 1731 | 🟢 **34** |
| ignorecase | 197 | 179 | 🔴 1730 | 🟢 **34** |
| ips | 197 | 179 | 🔴 1729 | 🟢 **33** |
| replace | 197 | 179 | 🔴 1732 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: regex-interp-time unit=" s" title="regex: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.2; best of 5 runs" -->
![regex: run time, interpreters](../charts/regex-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 0.125 | 0.114 | 0.145 | 0.0856 | 0.143 | 🟢 **0.0531** | 🔴 0.806 | 0.559 | 0.159 |
| ignorecase | 0.0566 | 🟢 **0.0487** | 🔴 1.49 | 0.112 | 0.161 | 🟢 **0.0474** | 1.28 | 1.06 | 0.392 |
| ips | 0.159 | 🟢 **0.125** | 1.13 | 0.177 | 0.187 | 0.221 | 🔴 1.89 | 1.51 | 0.462 |
| replace | 0.224 | 0.21 | 2.1 | 🟢 **0.179** | 0.654 | 0.272 | 🔴 3.34 | 🔴 3.32 | 2.81 |

### Interpreters: peak memory, MB

<!-- chart: regex-interp-memory unit=" MB" title="regex: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.2; best of 5 runs" -->
![regex: peak memory, interpreters](../charts/regex-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 133.7 | 140.6 | 204.8 | 139.4 | 🔴 362.6 | 154.8 | 🟢 **105.1** | 258.4 | 128.1 |
| ignorecase | 122.6 | 128.0 | 213.3 | 🟢 **118.8** | 🔴 365.1 | 127.7 | 201.0 | 🔴 354.8 | 🟢 **120.0** |
| ips | 210.6 | 217.3 | 256.1 | 118.7 | 🔴 408.0 | 155.0 | 🟢 **105.3** | 258.4 | 148.5 |
| replace | 321.7 | 327.3 | 339.3 | 211.4 | 443.8 | 219.8 | 🟢 **178.7** | 🔴 530.0 | 201.9 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 10 / 99 | 12 / 165 | 35 / 332 | 7 / 82 | 4 / 75 | 7 / 95 | 7 / 87 | 3 / 69 |
| ignorecase | 5 / 49 | 7 / 109 | 33 / 290 | 3 / 49 | 3 / 43 | 2 / 50 | 8 / 75 | 2 / 32 |
| ips | 5 / 89 | 7 / 140 | 33 / 330 | 3 / 80 | 3 / 77 | 2 / 85 | 6 / 104 | 2 / 66 |
| replace | 5 / 58 | 7 / 116 | 30 / 300 | 3 / 56 | 3 / 56 | 2 / 61 | 3 / 59 | 2 / 42 |


## csv

csv.read into structs needs `csv.read(Row, text)`, which waits for the code that json.read makes
(claude/modules-io); until then it has no Fledge column. stream: Fledge keeps the memory of every row, because
the reader is changed in the loop and the compiler does not free what it may still hold.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, median of 5 runs; other agents were running (load 14-19).
rustc 1.99.1, Apple clang 17.0.0; Python 3.15.2, PHP 8.6.1, Node.js 22.23, Bun 1.4.5, Ruby 4.0.10, Lua 5.5.1,
LuaJIT 2.1.

A table of 1M rows, 50 MB (gen.py), some fields quoted. Rust: the csv crate (with serde for read). read: into
structs; parse: into rows of texts; write: 1M rows to text; stream: a file row by row. Run from source: Python csv,
PHP fgetcsv/fputcsv, Ruby's csv gem. JavaScript and Lua have no CSV reader in their standard libraries (–).

### Compiled: run time, seconds

<!-- chart: csv-time unit=" s" title="csv: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.2; median of 5 runs" -->
![csv: run time, compiled](../charts/csv-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **0.159** | 0.257 | 🔴 0.266 |
| read | – | – | 0.32 |
| stream | 🟢 **0.187** | 🔴 0.275 | 0.194 |
| write | 🟢 **0.126** | 🔴 0.288 | 0.142 |

### Compiled: peak memory, MB

<!-- chart: csv-memory unit=" MB" title="csv: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.2; median of 5 runs" -->
![csv: peak memory, compiled](../charts/csv-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **251.4** | 🟢 **251.2** | 🔴 259.7 |
| read | – | – | 268.3 |
| stream | 🔴 307.9 | 🔴 307.9 | 🟢 **2.2** |
| write | 159.9 | 🔴 172.6 | 🟢 **31.1** |

### Compiled: size of the program, KB

<!-- chart: csv-size unit=" KB" title="csv: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.2; median of 5 runs" -->
![csv: program size](../charts/csv-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 163 | 🟢 **146** | 🔴 467 |
| read | – | – | 503 |
| stream | 163 | 🟢 **146** | 🔴 466 |
| write | 161 | 🟢 **146** | 🔴 463 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: csv-interp-time unit=" s" title="csv: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.2; median of 5 runs" -->
![csv: run time, interpreters](../charts/csv-interp-time.svg)

| | fledge interp | fledge run | python | php | ruby |
|---|---:|---:|---:|---:|---:|
| parse | 0.607 | 🟢 **0.279** | 1.15 | 1.01 | 🔴 8.45 |
| read | – | – | 2.14 | 🟢 **1.18** | 🔴 12.7 |
| stream | 0.724 | 🟢 **0.305** | 0.683 | 0.808 | 🔴 8.24 |
| write | 0.5 | 0.335 | 0.683 | 🟢 **0.26** | 🔴 1.95 |

### Interpreters: peak memory, MB

<!-- chart: csv-interp-memory unit=" MB" title="csv: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.2; median of 5 runs" -->
![csv: peak memory, interpreters](../charts/csv-interp-memory.svg)

| | fledge interp | fledge run | python | php | ruby |
|---|---:|---:|---:|---:|---:|
| parse | 275.3 | 🟢 **260.5** | 462.2 | 494.5 | 🔴 611.7 |
| read | – | – | 🔴 408.3 | 🟢 **341.2** | 🔴 403.0 |
| stream | 🔴 330.9 | 317.6 | 🟢 **11.5** | 22.9 | 19.1 |
| write | 🔴 274.0 | 183.9 | 77.2 | 79.5 | 🟢 **47.0** |

### Size of the source: lines / tokens

| | fledge | rust | python | php | ruby |
|---|---:|---:|---:|---:|---:|
| parse | 5 / 66 | 8 / 169 | 4 / 65 | 7 / 114 | 3 / 56 |
| read | – | 21 / 252 | 15 / 177 | 23 / 294 | 7 / 168 |
| stream | 16 / 98 | 11 / 135 | 9 / 71 | 10 / 120 | 7 / 58 |
| write | 10 / 151 | 13 / 216 | 9 / 163 | 9 / 215 | 8 / 147 |

## http

Servers: `GET /` answers `Hello, World!`, `GET /items?n=10` a JSON array of 10 objects built by the handler.
Each server gets one thread (`FLEDGE_HTTP_THREADS=1`; C is the same engine, std/http.c, with handlers written in
C; Rust is axum on a one-thread tokio runtime), and the load comes from four wrk processes at once, so the
generator has eight threads for one server thread. Before, with four server threads and one wrk, every compiled
server stopped near 130,000 requests/s, the limit of wrk and of the loopback on this machine, and tied. "CPU per request" is the user and system time
of the server divided by the requests it answered: the cost of each server, kernel work included. TLS: the same
over HTTPS (TLS 1.3, ECDSA P-256 certificate, keep-alive), for the Fledge engine; axum would need rustls, which is
not installed. Node, Bun and Python (asyncio) have one thread; PHP is one process with `stream_select`; Ruby has a
thread per connection. Lua has no sockets in its standard library, and `fledge run --interpret` cannot give a
Fledge function to C, so these are n/a. Memory: resident size after the load (OpenSSL adds about 7 MB).
C# is ASP.NET Core minimal API on Kestrel with the slim builder of the AOT template (JIT and NativeAOT; logging off,
System.Text.Json with source generation), Java and Kotlin the JDK's `com.sun.net.httpserver` with a virtual thread per
request and Jackson 2.20, Go `net/http` and `encoding/json`, Zig `std.http.Server` with a task of `std.Io.Threaded` per
connection and `std.json`. .NET and the JVM see THREADS processors (`DOTNET_PROCESSOR_COUNT`, `-XX:ActiveProcessorCount`),
Go gets `GOMAXPROCS`; Zig has a thread per connection, so it is not held to one thread. Swift has no HTTP server
without packages (SwiftNIO, Vapor, Hummingbird), which were left out for disk space; it is only a client.
Their clients: C# `HttpClient`, Java and Kotlin `java.net.http.HttpClient`, Go `net/http`, Swift `URLSession`, Zig
`std.http.Client`, each reading the whole body into memory, as Rust's ureq does.
Client: 10 downloads of 64 MB from a local Node server; `c` is the curl
command, Python urllib, Ruby Net::HTTP, PHP the curl extension, Node and Bun `fetch`. Fledge keeps every body it
read until the program ends (loops do not free data above 4 KB), hence the peak memory.

Apple M3 Ultra, macOS 15.6, 2026-12-18, load about 15 (other agents). Servers: 1 thread(s) where they have threads; load from 4 wrk processes at once, 2 threads each, 64 connections in all, 5 s per run, best of 3. Downloads: 10 x 64 MB from a local Node server, best of 3.

### Server, compiled: requests per second

<!-- chart: http-compiled-rps unit="/s" higher title="http server (compiled): requests per second" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (compiled): requests per second](../charts/http-compiled-rps.svg)

<!-- higher is better -->
| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| hello | 113,469 | 111,622 | 🔴 99,127 | 🟢 **119,357** |
| JSON, 10 items | 🟢 **105,311** | 96,501 | 🔴 70,799 | 93,132 |
| hello, TLS | 🟢 **86,382** | 🔴 83,833 | n/a | 🟢 **88,111** |

### Server, compiled: CPU time of the server per request, us

<!-- chart: http-compiled-cpu unit=" us" title="http server (compiled): CPU per request" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (compiled): CPU per request](../charts/http-compiled-cpu.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| hello | 8.7 | 8.8 | 🔴 10.0 | 🟢 **8.4** |
| JSON, 10 items | 🟢 **9.4** | 10.1 | 🔴 14.1 | 10.7 |
| hello, TLS | 🟢 **11.4** | 🔴 11.7 | n/a | 🟢 **11.3** |

### Server, compiled: latency under load, ms

<!-- chart: http-compiled-latency unit=" ms" title="http server (compiled): latency" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (compiled): latency](../charts/http-compiled-latency.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| hello p50 | 🟢 **0.54** | 🟢 **0.54** | 🔴 0.64 | 🟢 **0.53** |
| hello p99 | 1.14 | 🔴 1.19 | 🟢 **0.99** | 1.06 |
| JSON p50 | 🟢 **0.59** | 0.62 | 🔴 0.88 | 0.65 |
| JSON p99 | 🟢 **1.23** | 🔴 1.41 | 1.34 | 1.36 |
| TLS p50 | 0.69 | 0.70 | n/a | 0.69 |
| TLS p99 | 🔴 1.57 | 🔴 1.60 | n/a | 🟢 **1.44** |

### Server, compiled: memory after the load, MB

<!-- chart: http-compiled-memory unit=" MB" title="http server (compiled): memory" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (compiled): memory](../charts/http-compiled-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| memory, MB | 🟢 **4.6** | 4.8 | 🔴 18.7 | 5.1 |
| memory with TLS, MB | 12.4 | 12.4 | n/a | 12.5 |

### Server, compiled: size

<!-- chart: http-compiled-size unit="" title="http server (compiled): size" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (compiled): size](../charts/http-compiled-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| binary, KB | 215 | 🟢 **182** | 🔴 1067 | 🟢 **180** |
| source: lines / tokens | 31 / 287 | 31 / 287 | 27 / 405 | 57 / 766 |

### Server, interpreters: requests per second

<!-- chart: http-interpreters-rps unit="/s" higher title="http server (interpreters): requests per second" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (interpreters): requests per second](../charts/http-interpreters-rps.svg)

<!-- higher is better -->
| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello | 🟢 **114,942** | n/a | 65,332 | 63,757 | 100,339 | 🟢 **113,964** | 🔴 29,548 | n/a | n/a |
| JSON, 10 items | 73,565 | n/a | 34,981 | 53,469 | 82,575 | 🟢 **87,199** | 🔴 14,231 | n/a | n/a |
| hello, TLS | 91,541 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, interpreters: CPU time of the server per request, us

<!-- chart: http-interpreters-cpu unit=" us" title="http server (interpreters): CPU per request" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (interpreters): CPU per request](../charts/http-interpreters-cpu.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello | 🟢 **8.6** | n/a | 15.4 | 16.3 | 10.1 | 🟢 **8.7** | 🔴 47.2 | n/a | n/a |
| JSON, 10 items | 🟢 **9.9** | n/a | 28.7 | 18.9 | 12.5 | 11.5 | 🔴 80.8 | n/a | n/a |
| hello, TLS | 10.9 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, interpreters: latency under load, ms

<!-- chart: http-interpreters-latency unit=" ms" title="http server (interpreters): latency" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (interpreters): latency](../charts/http-interpreters-latency.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello p50 | 🟢 **0.54** | n/a | 0.94 | 0.94 | 0.62 | 🟢 **0.54** | 🔴 2.10 | n/a | n/a |
| hello p99 | 🟢 **1.15** | n/a | 1.55 | 2.11 | 1.26 | 1.26 | 🔴 3.97 | n/a | n/a |
| JSON p50 | 🟢 **0.64** | n/a | 1.72 | 1.12 | 0.74 | 0.71 | 🔴 4.55 | n/a | n/a |
| JSON p99 | 🔴 195.68 | n/a | 2.79 | 2.28 | 🟢 **1.50** | 1.60 | 12.50 | n/a | n/a |
| TLS p50 | 0.66 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |
| TLS p99 | 1.39 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, interpreters: memory after the load, MB

<!-- chart: http-interpreters-memory unit=" MB" title="http server (interpreters): memory" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (interpreters): memory](../charts/http-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| memory, MB | 🟢 **13.3** | n/a | 21.9 | 🔴 138.3 | 49.5 | 23.5 | 23.0 | n/a | n/a |
| memory with TLS, MB | 20.2 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, interpreters: size

<!-- chart: http-interpreters-size unit="" title="http server (interpreters): size" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http server (interpreters): size](../charts/http-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 31 / 287 | n/a | 23 / 352 | 20 / 310 | 13 / 160 | 49 / 635 | 26 / 282 | n/a | n/a |

### Client, compiled: download throughput, MB/s

<!-- chart: http-compiled-download unit=" MB/s" higher title="http client (compiled): download" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http client (compiled): download](../charts/http-compiled-download.svg)

<!-- higher is better -->
| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 10 x 64 MB | 🟢 **2,122** | 2,054 | 🔴 1,795 | 1,863 |

<!-- chart: http-compiled-download-memory unit=" MB" title="http client (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http client (compiled): peak memory](../charts/http-compiled-download-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| peak memory, MB | 140 | 139 | 🔴 355 | 🟢 **5** |

### Client, interpreters: download throughput, MB/s

<!-- chart: http-interpreters-download unit=" MB/s" higher title="http client (interpreters): download" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http client (interpreters): download](../charts/http-interpreters-download.svg)

<!-- higher is better -->
| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 x 64 MB | 2,112 | 1,905 | 1,740 | 1,296 | 🟢 **4,610** | 2,310 | 🔴 880 | n/a | n/a |

<!-- chart: http-interpreters-download-memory unit=" MB" title="http client (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 15" -->
![http client (interpreters): peak memory](../charts/http-interpreters-download-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| peak memory, MB | 147 | 142 | 200 | 🔴 695 | 215 | 🟢 **91** | 304 | n/a | n/a |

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

## llm

The client of `llm`, without a real provider: `bench/modules/llm/bench.py` (also `bench/run.py --modules llm`). Each program builds the request body, posts it, and reads the answer's text and usage; the stream sums the text pieces. Per request about 70 µs, nearly all of it the local HTTP round trip; the stream shows the cost of parsing server-sent events. The Fledge programs use the module, the others write the Anthropic JSON by hand.

Apple M3 Ultra, macOS 15.6, 2026-12-18, load about 14 (other agents); median of 5 runs. Client against a local Node mock of the Anthropic Messages API (bench/modules/llm/mock.mjs): 2,000 requests one after the other, each answer parsed; then one stream of 200,000 text_delta events (24 MB). Lua and LuaJIT have no HTTP client in their standard libraries. The memory of the C stream is json-c's (5 MB without parsing); Fledge keeps the strings of a stream until the call returns (no garbage collector).

### Compiled: run time, seconds

<!-- chart: llm-compiled-time unit=" s" title="llm (compiled): run time" caption="Apple M3 Ultra, 2026-12-18, load 14" -->
![llm (compiled): run time](../charts/llm-compiled-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 2,000 requests | 🟢 **0.141** | 🔴 0.187 | 🟢 **0.144** | 0.150 |
| stream, 200,000 pieces | 🟢 **0.078** | 0.082 | 0.164 | 🔴 0.286 |

### Compiled: peak memory, MB

<!-- chart: llm-compiled-memory unit=" MB" title="llm (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 14" -->
![llm (compiled): peak memory](../charts/llm-compiled-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 2,000 requests | 21.4 | 🔴 22.4 | 🟢 **3.8** | 16.3 |
| stream, 200,000 pieces | 126.1 | 131.5 | 🟢 **12.5** | 🔴 310.8 |

### Compiled: size

<!-- chart: llm-compiled-size unit="" title="llm (compiled): size" caption="Apple M3 Ultra, 2026-12-18, load 14" -->
![llm (compiled): size](../charts/llm-compiled-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| binary, KB | 296 | 235 | 🔴 1627 | 🟢 **35** |
| source: lines / tokens | 23 / 212 | 23 / 212 | 60 / 760 | 120 / 1447 |

### Interpreters: run time, seconds

<!-- chart: llm-interpreters-time unit=" s" title="llm (interpreters): run time" caption="Apple M3 Ultra, 2026-12-18, load 14" -->
![llm (interpreters): run time](../charts/llm-interpreters-time.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 2,000 requests | 0.146 | 0.164 | 0.259 | 🔴 0.603 | 🟢 **0.134** | 0.239 | 0.505 | n/a | n/a |
| stream, 200,000 pieces | 0.087 | 0.142 | 0.624 | 0.251 | 🟢 **0.062** | 0.207 | 🔴 0.723 | n/a | n/a |

### Interpreters: peak memory, MB

<!-- chart: llm-interpreters-memory unit=" MB" title="llm (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 14" -->
![llm (interpreters): peak memory](../charts/llm-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 2,000 requests | 35.3 | 26.7 | 🟢 **16.0** | 🔴 129.1 | 31.3 | 23.8 | 24.2 | n/a | n/a |
| stream, 200,000 pieces | 🔴 141.0 | 131.5 | 🟢 **32.2** | 110.2 | 70.3 | 37.0 | 61.4 | n/a | n/a |

### Interpreters: size

<!-- chart: llm-interpreters-size unit="" title="llm (interpreters): size" caption="Apple M3 Ultra, 2026-12-18, load 14" -->
![llm (interpreters): size](../charts/llm-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 23 / 212 | 23 / 212 | 38 / 518 | 39 / 577 | 39 / 577 | 43 / 723 | 48 / 553 | n/a | n/a |

## math, random, encoding, time, unicode

Each of these five has two kinds of tables: compiled (Fledge `build --release`, Fledge `build`, Rust with the crates
named, C where natural) and interpreters (`fledge run --interpret`, `fledge run` with its JIT as a reference,
Python 3.10, PHP 8.6, Node 22, Bun 1.4, Lua 5.5, LuaJIT 2.1, Ruby 4.0), each with the usual library for the task.
A language without what a task needs has no version there (–). Median of 3 runs after one unmeasured run, only 3 because
the load average was about 20 (other agents on the machine). Tokens here are rough: words, numbers and other characters.

## Inlining across `use`

Calls into modules were 1.5 to 2.5 times slower than in C. The cause was not freeing memory per round (no
loop here does), but calls the C compiler could not inline: since release builds compile in units, a module's
Fledge functions and its C were in other units; libm was called under a name of its own, so clang did not know
`sin` (two `sin(x)` were two calls, `ceil` a call instead of an instruction); random.int was three calls deep.
Now each unit gets copies of the small functions of the modules it calls and of their C (src/inline.rs), libm is
called by its own name, and Cranelift (`fledge build`, `fledge run`) inlines small module functions.
"before" is the compiler of claude/project-thread-40oem9 at 18b715c, "after" this branch; same runs.
The tables of math, random and encoding further down are newer: encoding/numbers now writes into one `[u8]` with `encoding.put_le`, and `fledge build` steps random's generator in its own code.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

<!-- chart: modules-inline-time unit=" s" title="Calls into modules: run time before and after inlining" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load about 20; median of 7 interleaved runs" -->
![Calls into modules: run time before and after inlining](../charts/modules-inline-time.svg)

| Run time, s | fledge release before | fledge release after | fledge before | fledge after | rust | c |
|---|---:|---:|---:|---:|---:|---:|
| random/ints | 🔴 0.147 | 🟢 **0.0616** | 🔴 0.150 | 0.113 | 🔴 0.151 | 🟢 **0.0614** |
| random/floats | 🔴 0.140 | 0.0561 | 0.112 | 0.105 | 🟢 **0.0515** | 0.0618 |
| random/shuffle | 0.509 | 🟢 **0.222** | 🔴 0.623 | 🟢 **0.224** | 0.528 | 0.230 |
| math/trig | 🔴 0.140 | 0.0946 | 🔴 0.139 | 🔴 0.139 | 🟢 **0.0897** | 0.0927 |
| math/explog | 🔴 0.100 | 0.0948 | 🔴 0.0983 | 🔴 0.0976 | 🟢 **0.0865** | 0.0912 |
| encoding/numbers | 0.247 | 0.258 | 🔴 0.345 | 🔴 0.344 | 🟢 **0.0170** | 0.0187 |

### math

## math

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.6; median of 3 runs. 5 million points through sin, cos, tan, atan2, hypot, asin (trig), and pow, exp, the logarithms and rounding (explog). All compiled versions call libm; Node and Bun have their own sin and cos.

### Compiled: run time, seconds

<!-- chart: math-time unit=" s" title="math: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.6; median of 3 runs" -->
![math: run time, compiled](../charts/math-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| explog | 🔴 0.094 | 🔴 0.0959 | 🟢 **0.0849** | 0.09 |
| trig | 0.0939 | 🔴 0.139 | 🟢 **0.0889** | 0.0924 |

### Compiled: peak memory, MB

<!-- chart: math-memory unit=" MB" title="math: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.6; median of 3 runs" -->
![math: peak memory, compiled](../charts/math-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| explog | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |
| trig | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |

### Compiled: size of the program, KB

<!-- chart: math-size unit=" KB" title="math: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.6; median of 3 runs" -->
![math: program size](../charts/math-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| explog | 142 | 127 | 🔴 425 | 🟢 **33** |
| trig | 142 | 127 | 🔴 425 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: math-interp-time unit=" s" title="math: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.6; median of 3 runs" -->
![math: run time, interpreters](../charts/math-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| explog | 1.53 | 0.1 | 🔴 2.61 | 0.587 | 0.341 | 0.106 | 0.862 | 🟢 **0.0733** | 1.4 |
| trig | 1.53 | 0.141 | 🔴 2.1 | 0.494 | 0.268 | 0.139 | 0.744 | 🟢 **0.0983** | 1.28 |

### Interpreters: peak memory, MB

<!-- chart: math-interp-memory unit=" MB" title="math: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.6; median of 3 runs" -->
![math: peak memory, interpreters](../charts/math-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| explog | 4.1 | 7.0 | 9.6 | 23.0 | 🔴 38.8 | 25.0 | 🟢 **1.5** | 1.6 | 15.8 |
| trig | 4.1 | 6.9 | 9.4 | 23.1 | 🔴 39.1 | 24.5 | 🟢 **1.5** | 1.6 | 15.9 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| explog | 9 / 122 | 8 / 133 | 11 / 138 | 8 / 141 | 7 / 129 | 7 / 161 | 9 / 142 | 6 / 96 |
| trig | 9 / 109 | 8 / 112 | 11 / 127 | 6 / 97 | 7 / 113 | 6 / 113 | 8 / 127 | 6 / 92 |

## random

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0; median of 3 runs. 50 million random.int(1, 100) (ints) and random.f64() (floats); five shuffles of 10 million ints and a million picks (shuffle). Fledge and C: xoshiro256**; Rust: rand 0.9 SmallRng; the others their own generator. They print means, so the sequences need not agree.

### Compiled: run time, seconds

<!-- chart: random-time unit=" s" title="random: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.2; median of 3 runs" -->
![random: run time, compiled](../charts/random-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| floats | 0.0555 | 0.0534 | 🟢 **0.05** | 🔴 0.0599 |
| ints | 🟢 **0.0605** | 🟢 **0.0615** | 🔴 0.15 | 🟢 **0.0605** |
| shuffle | 🟢 **0.19** | 🟢 **0.189** | 🔴 0.415 | 🟢 **0.194** |

### Compiled: peak memory, MB

<!-- chart: random-memory unit=" MB" title="random: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.2; median of 3 runs" -->
![random: peak memory, compiled](../charts/random-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| floats | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |
| ints | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |
| shuffle | 39.4 | 39.4 | 39.6 | 39.3 |

### Compiled: size of the program, KB

<!-- chart: random-size unit=" KB" title="random: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.2; median of 3 runs" -->
![random: program size](../charts/random-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| floats | 142 | 127 | 🔴 425 | 🟢 **33** |
| ints | 142 | 127 | 🔴 425 | 🟢 **33** |
| shuffle | 143 | 143 | 🔴 425 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: random-interp-time unit=" s" title="random: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.2; median of 3 runs" -->
![random: run time, interpreters](../charts/random-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| floats | 0.6 | 🟢 **0.0556** | 2.95 | 0.945 | 0.32 | 🟢 **0.0571** | 1.04 | 0.272 | 🔴 3.23 |
| ints | 2.22 | 🟢 **0.0648** | 🔴 19.5 | 1.03 | 0.337 | 0.0786 | 1.46 | 0.271 | 6.64 |
| shuffle | 0.285 | 🟢 **0.212** | 🔴 23.2 | 1.28 | 1.22 | 0.404 | 5.56 | 0.697 | 2.34 |

### Interpreters: peak memory, MB

<!-- chart: random-interp-memory unit=" MB" title="random: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.2; median of 3 runs" -->
![random: peak memory, interpreters](../charts/random-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| floats | 3.2 | 4.9 | 9.3 | 22.8 | 🔴 39.4 | 24.1 | 🟢 **1.5** | 1.6 | 16.5 |
| ints | 4.0 | 5.2 | 9.9 | 23.0 | 🔴 38.9 | 24.3 | 🟢 **1.5** | 1.6 | 16.0 |
| shuffle | 🟢 **42.1** | 🟢 **43.2** | 🔴 392.4 | 175.4 | 116.6 | 180.6 | 238.1 | 129.7 | 99.5 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| floats | 10 / 62 | 11 / 102 | 26 / 333 | 7 / 50 | 8 / 79 | 6 / 60 | 6 / 56 | 5 / 44 |
| ints | 10 / 59 | 11 / 100 | 34 / 410 | 7 / 50 | 8 / 74 | 6 / 67 | 6 / 57 | 5 / 44 |
| shuffle | 14 / 77 | 16 / 170 | 46 / 562 | 10 / 74 | 11 / 111 | 17 / 183 | 14 / 149 | 7 / 62 |

## encoding

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs (`--min`, other agents were running). Base64 and hex of 32 MB and back (Rust: crates base64 0.22, hex 0.4); 4 million u32 and f64 to bytes and back (numbers). Lua has neither base64 nor hex; LuaJIT has no string.pack.

ASM: base64 and hex have hand-written vector code both ways (std/encoding.c): NEON on ARM64 (vld3/vst4 and table lookups for base64, vst2/vld2 for hex), AVX2 for base64 and SSE2 for hex on x86-64, chosen at start; plain C does the rest of each text and reports errors. `fledge --release no-asm` is the same program with `FLEDGE_NO_ASM=1`: base64 0.048 -> 0.030 s, hex 0.075 -> 0.032 s. `fledge` (fast build) links the same runtime library and gains as much.

### Compiled: run time, seconds

<!-- chart: encoding-time unit=" s" title="encoding: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs" -->
![encoding: run time, compiled](../charts/encoding-time.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| base64 | 🟢 **0.0299** | 🔴 0.0477 | 🟢 **0.0294** | 0.0338 | 0.0369 |
| hex | 🟢 **0.0322** | 0.0747 | 🟢 **0.0315** | 🔴 0.402 | 0.0626 |
| numbers | 0.0171 | 0.0197 | 🔴 0.0832 | 🟢 **0.0159** | 0.0191 |

### Compiled: peak memory, MB

<!-- chart: encoding-memory unit=" MB" title="encoding: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs" -->
![encoding: peak memory, compiled](../charts/encoding-memory.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| base64 | 🔴 182.7 | 🔴 182.7 | 🔴 182.7 | 🟢 **108.1** | 🟢 **107.9** |
| hex | 🔴 225.3 | 🔴 225.3 | 🔴 225.3 | 137.5 | 🟢 **129.2** |
| numbers | 🔴 92.8 | 🔴 92.8 | 🔴 92.8 | 55.2 | 🟢 **46.9** |

### Compiled: size of the program, KB

<!-- chart: encoding-size unit=" KB" title="encoding: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs" -->
![encoding: program size](../charts/encoding-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| base64 | 163 | 147 | 🔴 446 | 🟢 **33** |
| hex | 163 | 147 | 🔴 445 | 🟢 **33** |
| numbers | 161 | 147 | 🔴 425 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: encoding-interp-time unit=" s" title="encoding: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs" -->
![encoding: run time, interpreters](../charts/encoding-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| base64 | 0.0323 | 0.0339 | 0.0497 | 0.0667 | 0.0704 | 🟢 **0.0273** | – | 🔴 0.083 |
| hex | 0.0326 | 0.0356 | 0.0554 | 0.116 | 0.0994 | 🟢 **0.0297** | – | 🔴 0.324 |
| numbers | 1.51 | 0.0896 | 🔴 2.16 | 0.66 | 0.112 | 🟢 **0.028** | 1.85 | 1.45 |

### Interpreters: peak memory, MB

<!-- chart: encoding-interp-memory unit=" MB" title="encoding: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs" -->
![encoding: peak memory, interpreters](../charts/encoding-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| base64 | 186.3 | 🔴 192.2 | 🟢 **117.1** | 128.9 | 139.7 | 129.3 | – | 129.7 |
| hex | 🔴 229.0 | 🔴 234.5 | 🟢 **138.1** | 150.1 | 160.2 | 150.6 | – | 151.0 |
| numbers | 97.2 | 100.6 | 🔴 1103.4 | 374.3 | 85.7 | 71.1 | 342.9 | 🟢 **60.4** |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| base64 | 8 / 63 | 10 / 131 | 56 / 869 | 6 / 68 | 5 / 75 | 5 / 79 | – | 5 / 49 |
| hex | 8 / 63 | 8 / 115 | 31 / 415 | 6 / 65 | 5 / 73 | 5 / 79 | – | 5 / 51 |
| numbers | 21 / 165 | 18 / 206 | 29 / 351 | 16 / 150 | 15 / 195 | 13 / 158 | 15 / 142 | 11 / 113 |

## time

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs. A million times formatted (format) and parsed with offsets (parse); 10 million readings of each clock (now). Rust: chrono 0.4; C: strftime, strptime, timegm of the system, slow on macOS. Lua has no clock in milliseconds and no parser.

### Compiled: run time, seconds

<!-- chart: time-time unit=" s" title="time: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![time: run time, compiled](../charts/time-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| format | 🟢 **0.0678** | 0.0763 | 0.351 | 🔴 0.444 |
| now | 0.378 | 🟢 **0.361** | 🔴 0.425 | 0.382 |
| parse | 🟢 **0.0641** | 0.0829 | 0.182 | 🔴 5.61 |

### Compiled: peak memory, MB

<!-- chart: time-memory unit=" MB" title="time: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![time: peak memory, compiled](../charts/time-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| format | 🔴 39.4 | 🔴 39.4 | 2.2 | 🟢 **1.5** |
| now | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |
| parse | 🔴 88.1 | 🔴 88.2 | 25.3 | 🟢 **1.5** |

### Compiled: size of the program, KB

<!-- chart: time-size unit=" KB" title="time: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![time: program size](../charts/time-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| format | 68 | 144 | 🔴 461 | 🟢 **33** |
| now | 51 | 144 | 🔴 426 | 🟢 **33** |
| parse | 69 | 144 | 🔴 484 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: time-interp-time unit=" s" title="time: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![time: run time, interpreters](../charts/time-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| format | 0.137 | 🟢 **0.0844** | 🔴 1.87 | 0.397 | 0.39 | 0.186 | 🔴 1.88 | 0.543 | 1.27 |
| now | 0.745 | 🟢 **0.362** | 🔴 2.26 | 0.455 | 0.635 | 0.587 | – | – | 1.52 |
| parse | 0.17 | 🟢 **0.094** | 🔴 5.65 | 0.592 | 0.336 | 0.203 | – | – | 5.2 |

### Interpreters: peak memory, MB

<!-- chart: time-interp-memory unit=" MB" title="time: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![time: peak memory, interpreters](../charts/time-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| format | 42.2 | 🔴 45.1 | 10.8 | 22.7 | 40.9 | 40.6 | 2.6 | 🟢 **2.1** | 17.7 |
| now | 🟢 **3.3** | 7.0 | 9.0 | 22.8 | 🔴 40.6 | 24.5 | – | – | 16.1 |
| parse | 91.0 | 93.6 | 🟢 **11.4** | 115.4 | 🔴 215.4 | 173.6 | – | – | 17.5 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| format | 12 / 88 | 12 / 127 | 15 / 149 | 9 / 90 | 9 / 125 | 14 / 333 | 8 / 100 | 8 / 91 |
| now | 18 / 77 | 18 / 132 | 17 / 146 | 13 / 66 | 15 / 107 | 14 / 88 | – | 11 / 79 |
| parse | 8 / 83 | 10 / 133 | 22 / 211 | 5 / 80 | 6 / 75 | 6 / 103 | – | 5 / 79 |

## unicode

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.4; median of 3 runs. Upper and lower case of 16 MB in nine scripts (case), NFC of the same text decomposed (nfc), code points, display width and letters (count). Rust: std, unicode-normalization 0.1, unicode-width 0.2. C and Lua have no Unicode tables without a library such as ICU.

### Compiled: run time, seconds

<!-- chart: unicode-time unit=" s" title="unicode: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.4; median of 3 runs" -->
![unicode: run time, compiled](../charts/unicode-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| case | 🟢 **0.118** | 0.16 | 🔴 0.233 |
| count | 🟢 **0.135** | 0.2 | 🔴 0.219 |
| nfc | 🟢 **0.111** | 0.136 | 🔴 0.207 |

### Compiled: peak memory, MB

<!-- chart: unicode-memory unit=" MB" title="unicode: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.4; median of 3 runs" -->
![unicode: peak memory, compiled](../charts/unicode-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| case | 🔴 129.4 | 🔴 129.4 | 🟢 **49.5** |
| count | 🔴 114.4 | 🔴 114.4 | 🟢 **17.5** |
| nfc | 🔴 86.2 | 🔴 86.2 | 🟢 **36.0** |

### Compiled: size of the program, KB

<!-- chart: unicode-size unit=" KB" title="unicode: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.4; median of 3 runs" -->
![unicode: program size](../charts/unicode-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| case | 🟢 **182** | 273 | 🔴 447 |
| count | 🟢 **198** | 273 | 🔴 463 |
| nfc | 🟢 **182** | 273 | 🔴 560 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: unicode-interp-time unit=" s" title="unicode: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.4; median of 3 runs" -->
![unicode: run time, interpreters](../charts/unicode-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| case | 0.313 | 🟢 **0.166** | 0.208 | 0.268 | 0.306 | 0.188 | 🔴 0.337 |
| count | 🔴 1.7 | 🟢 **0.204** | 1.46 | 0.265 | – | – | – |
| nfc | 0.216 | 🟢 **0.149** | 0.39 | 0.254 | 0.234 | 0.166 | 🔴 1.22 |

### Interpreters: peak memory, MB

<!-- chart: unicode-interp-memory unit=" MB" title="unicode: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.4; median of 3 runs" -->
![unicode: peak memory, interpreters](../charts/unicode-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| case | 131.6 | 135.3 | 🔴 226.8 | 🟢 **54.8** | 129.8 | 86.6 | 79.9 |
| count | 🔴 117.3 | 🔴 120.4 | 66.8 | 🟢 **39.1** | – | – | – |
| nfc | 88.3 | 92.3 | 🔴 168.5 | 86.1 | 155.7 | 87.9 | 🟢 **52.4** |

### Size of the source: lines / tokens

| | fledge | rust | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|---:|
| case | 8 / 59 | 8 / 106 | 6 / 68 | 3 / 63 | 2 / 63 | 3 / 58 |
| count | 7 / 67 | 8 / 129 | 5 / 80 | 3 / 79 | – | – |
| nfc | 4 / 35 | 7 / 94 | 3 / 54 | 2 / 39 | 2 / 50 | 2 / 48 |

## vector

`particles`: particles moved in steps: add, scale, normalize, dot and a bounce per particle and step.
`transform`: each frame a model matrix from a quaternion, a camera (`look_at`) and a projection, then points
projected. Compiled: 200k particles x 100 steps, 1M points x 100 frames, all in f32: the components of Fledge's
`vec3` and `mat4` are f32 (`float`), C uses structs of `float` by value (with -ffp-contract=off, as Fledge), Rust
glam's Vec3, Mat4 and Quat. The sums at the end are f64 in every language. Interpreters: 1/5 of both counts, each
language with a small vector class (Lua a metatable, Ruby a Struct).

`vec3` and `mat4` are the built-in vector types, the same as in shaders (`a + b * dt`, `v.y = -v.y`), and values
(spec/values.md): an array of vec3 holds the numbers inline, and operators work in registers, so the release build
is as fast as C. Before f32 and value structs it took 0.52 s and 0.46 s (vec3 on the heap, f64).
Rust with glam is 3 times slower in `particles` (not looked into).

Output check: the compiled versions print the same numbers, except that clang and rustc join sin and cos of one
angle into one sincos call on macOS, whose last bit can differ from sinf and cosf, which every Fledge mode calls;
`transform` then differs in the 10th digit, so outputs are compared with a relative tolerance of 1e-6.
Python, PHP, Node.js, Bun, Lua, LuaJIT and Ruby compute in f64 (none of them has f32 vectors; Math.fround in
JS would not give the bits of sinf either): their output is checked against Fledge's with a tolerance of 1e-5.

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.10, PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 3.4). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-18, load 9 to 14 (other agents); best of 5 runs (`bench/run.py --modules vector 5 --min`).

### vector: run time, seconds

<!-- chart: vector-run-time unit=" s" title="vector: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 9.5" -->
![vector: run time, seconds](../charts/vector-run-time.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| particles, 200k x 100 | 🟢 **0.0235** | 🔴 0.0744 | 0.0244 | 🔴 0.0746 |
| transform, 1000k x 100 | 🟢 **0.098** | 🔴 0.262 | 🟢 **0.0958** | 0.112 |

### vector: peak memory, MB

<!-- chart: vector-memory unit=" MB" title="vector: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 9.5" -->
![vector: peak memory, MB](../charts/vector-memory.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| particles | 10.4 | 🔴 11.9 | 🟢 **5.8** | 6.0 |
| transform | 🔴 14.8 | 🔴 14.8 | 🟢 **12.6** | 🟢 **12.9** |

### vector: size of the program, KB

<!-- chart: vector-size unit=" KB" title="vector: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 9.5" -->
![vector: size of the program, KB](../charts/vector-size.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| vec | 161 | 146 | 🟢 **33** | 🔴 443 |

### vector: size of the source

<!-- chart: vector-source unit="" title="vector: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 9.5" -->
![vector: size of the source](../charts/vector-source.svg)

| | fledge --release | c | rust glam |
|---|---:|---:|---:|
| lines | 64 | 🔴 95 | 🟢 **49** |
| tokens | 🟢 **695** | 🔴 2104 | 836 |

### vector, interpreters: run time, seconds

<!-- chart: vector-interp-run-time unit=" s" title="vector, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 13.5" -->
![vector, interpreters: run time, seconds](../charts/vector-interp-run-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| particles, 40k x 20 | 0.212 | 🟢 **0.0119** | 1.35 | 0.603 | 0.184 | 0.076 | 🔴 2.22 | 0.11 | 2.02 |
| transform, 200k x 20 | 0.492 | 🟢 **0.02** | 🔴 2.07 | 0.492 | 0.102 | 0.0381 | 0.743 | 0.0291 | 1.96 |

### vector, interpreters: peak memory, MB

<!-- chart: vector-interp-memory unit=" MB" title="vector, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 13.5" -->
![vector, interpreters: peak memory, MB](../charts/vector-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| particles | 93.1 | 🟢 **15.1** | 22.1 | 32.6 | 🔴 135.0 | 67.0 | 53.1 | 47.8 | 23.9 |
| transform | 🟢 **14.6** | 17.5 | 41.5 | 47.1 | 🔴 93.9 | 45.6 | 33.9 | 37.4 | 31.7 |

### vector, interpreters: size of the source

<!-- chart: vector-interp-source unit="" title="vector, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 13.5" -->
![vector, interpreters: size of the source](../charts/vector-interp-source.svg)

| | fledge interp | python | php | node | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| lines | 🟢 **64** | 🟢 **65** | 67 | 🟢 **64** | 🔴 78 | 72 |
| tokens | 🟢 **695** | 1488 | 🔴 2091 | 1645 | 1652 | 1440 |

## image

A 4000 x 3000 picture with gradients, stripes and noise (gen.fdg), as PNG (30 MB) and JPEG (5 MB). `resize`,
`png-write` and `jpeg-write` read the JPEG first. Fledge uses stb_image and stb_image_write, its own resize
(triangle filter) and the system's zlib for PNG; `c stb` is stb as it comes; Rust is the image crate. Interpreters:
Python with Pillow 12.3, PHP with GD; Node.js, Lua and Ruby have no image library of their own and are left out.
The interpreter rows show that the work is in the libraries: Fledge's interpreter calls the same C code.

The PNG files differ: Fledge (zlib level 2) 26.5 MB, Pillow 24.8 MB, the image crate (fast mode) 31.9 MB, plain
stb 36 MB. Reading is half as fast as Rust's decoders: stb decodes more slowly, and Fledge copies the pixels once
more into its array. C has no `resize`: stb_image_resize2 is not vendored.

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.10, PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 3.4). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-18, load 16 to 23 (other agents); median of 5 runs.

### image: run time, seconds

<!-- chart: image-run-time unit=" s" title="image: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.9" -->
![image: run time, seconds](../charts/image-run-time.svg)

| | fledge --release | fledge | c stb | rust image |
|---|---:|---:|---:|---:|
| png-read | 🔴 0.245 | 0.237 | 🔴 0.244 | 🟢 **0.121** |
| jpeg-read | 🔴 0.112 | 🔴 0.111 | 0.103 | 🟢 **0.0571** |
| resize | 0.163 | 🔴 0.174 | – | 🟢 **0.155** |
| png-write | 0.77 | 0.775 | 🔴 1.94 | 🟢 **0.132** |
| jpeg-write | 🔴 0.238 | 🔴 0.239 | 0.229 | 🟢 **0.218** |

### image: peak memory, MB

<!-- chart: image-memory unit=" MB" title="image: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.9" -->
![image: peak memory, MB](../charts/image-memory.svg)

| | fledge --release | fledge | c stb | rust image |
|---|---:|---:|---:|---:|
| png-read | 🔴 160 | 🔴 160 | 114 | 🟢 **94** |
| jpeg-read | 🔴 110 | 🔴 110 | 🟢 **64** | 88 |
| resize | 🟢 **148** | 🟢 **148** | – | 🔴 239 |
| png-write | 164 | 164 | 🔴 199 | 🟢 **126** |
| jpeg-write | 🔴 120 | 🔴 120 | 🟢 **69** | 93 |

### image: size of the program, KB

<!-- chart: image-size unit=" KB" title="image: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.9" -->
![image: size of the program, KB](../charts/image-size.svg)

| | fledge --release | fledge | c stb | rust image |
|---|---:|---:|---:|---:|
| img | 🟢 **212** | 286 | 🟢 **208** | 🔴 1242 |

### image: size of the source

<!-- chart: image-source unit="" title="image: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.9" -->
![image: size of the source](../charts/image-source.svg)

| | fledge --release | c stb | rust image |
|---|---:|---:|---:|
| lines | 🟢 **22** | 🔴 33 | 27 |
| tokens | 🟢 **264** | 🔴 446 | 414 |

### image, interpreters: run time, seconds

<!-- chart: image-interp-run-time unit=" s" title="image, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.5" -->
![image, interpreters: run time, seconds](../charts/image-interp-run-time.svg)

| | fledge interp | fledge run | python | php |
|---|---:|---:|---:|---:|
| png-read | 🔴 0.251 | 🔴 0.255 | 0.227 | 🟢 **0.181** |
| jpeg-read | 🔴 0.118 | 🔴 0.12 | 🟢 **0.106** | 🔴 0.118 |
| resize | 0.165 | 0.169 | 🔴 0.191 | 🟢 **0.143** |
| png-write | 🟢 **0.771** | 🟢 **0.774** | 0.937 | 🔴 1.49 |
| jpeg-write | 🔴 0.239 | 🔴 0.242 | 🟢 **0.14** | 0.173 |

### image, interpreters: peak memory, MB

<!-- chart: image-interp-memory unit=" MB" title="image, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.5" -->
![image, interpreters: peak memory, MB](../charts/image-interp-memory.svg)

| | fledge interp | fledge run | python | php |
|---|---:|---:|---:|---:|
| png-read | 🔴 162.3 | 🔴 166.4 | 🟢 **110.2** | 116.0 |
| jpeg-read | 112.5 | 🔴 116.6 | 109.1 | 🟢 **70.7** |
| resize | 🔴 150.1 | 🔴 154.2 | 149.0 | 🟢 **85.2** |
| png-write | 🔴 166.0 | 🔴 170.0 | 🟢 **119.3** | 142.3 |
| jpeg-write | 122.0 | 🔴 126.1 | 115.6 | 🟢 **85.4** |

### image, interpreters: size of the source

<!-- chart: image-interp-source unit="" title="image, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.5" -->
![image, interpreters: size of the source](../charts/image-interp-source.svg)

| | fledge interp | python | php |
|---|---:|---:|---:|
| lines | 🔴 22 | 18 | 🟢 **15** |
| tokens | 🔴 264 | 🟢 **256** | 🔴 265 |

## audio

`tones`: one-second tones (sine, square, saw, triangle) made and summed. `mix`: one-second sounds placed into a
60-second stereo track at 44.1 kHz, then halved. Compiled: 1000 tones, 48000 sounds, plain loops over f32 in C and
Rust. Interpreters: 100 tones and 1200 sounds; Python uses numpy, Node.js and Bun Float32Array, PHP, Lua and Ruby
plain arrays of doubles (so their totals round differently and are not compared).

The Fledge program is large because miniaudio comes with the module. `tones` keeps 189 MB: the runtime does not
free big arrays at the end of a loop round, so all 1000 tones stay until the end.

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.10, PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 3.4). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-18, load 16 to 23 (other agents); median of 5 runs.

### audio: run time, seconds

<!-- chart: audio-run-time unit=" s" title="audio: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![audio: run time, seconds](../charts/audio-run-time.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| tones, 1000 | 🔴 0.18 | 🔴 0.176 | 🟢 **0.159** | 🟢 **0.156** |
| mix, 48000 | 0.434 | 🔴 0.438 | 🔴 0.448 | 🟢 **0.405** |

### audio: peak memory, MB

<!-- chart: audio-memory unit=" MB" title="audio: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![audio: peak memory, MB](../charts/audio-memory.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| tones | 🔴 189.1 | 🔴 189.1 | 🟢 **1.4** | 5.7 |
| mix | 23.0 | 23.0 | 22.8 | 23.1 |

### audio: size of the program, KB

<!-- chart: audio-size unit=" KB" title="audio: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![audio: size of the program, KB](../charts/audio-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| snd | 601 | 🔴 693 | 🟢 **33** | 444 |

### audio: size of the source

<!-- chart: audio-source unit="" title="audio: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![audio: size of the source](../charts/audio-source.svg)

| | fledge --release | c | rust |
|---|---:|---:|---:|
| lines | 🟢 **31** | 🔴 56 | 51 |
| tokens | 🟢 **301** | 🔴 675 | 604 |

### audio, interpreters: run time, seconds

<!-- chart: audio-interp-run-time unit=" s" title="audio, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.1" -->
![audio, interpreters: run time, seconds](../charts/audio-interp-run-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| tones, 100 | 0.0373 | 🟢 **0.0236** | 0.106 | 0.182 | 0.0853 | 0.0531 | 0.329 | 0.0502 | 🔴 0.994 |
| mix, 1200 | 0.0411 | 🟢 **0.0248** | 0.168 | 1.17 | 0.151 | 0.101 | 2.46 | 0.103 | 🔴 8.12 |

### audio, interpreters: peak memory, MB

<!-- chart: audio-interp-memory unit=" MB" title="audio, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.1" -->
![audio, interpreters: peak memory, MB](../charts/audio-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| tones | 22.7 | 26.1 | 43.0 | 23.8 | 🔴 58.8 | 43.5 | 28.6 | 🟢 **14.6** | 41.8 |
| mix | 🟢 **25.5** | 29.1 | 51.2 | 🔴 190.8 | 62.7 | 52.5 | 128.3 | 69.8 | 61.1 |

### audio, interpreters: size of the source

<!-- chart: audio-interp-source unit="" title="audio, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.1" -->
![audio, interpreters: size of the source](../charts/audio-interp-source.svg)

| | fledge interp | python | php | node | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| lines | 31 | 🟢 **24** | 36 | 42 | 🔴 45 | 36 |
| tokens | 🟢 **301** | 387 | 🔴 571 | 544 | 511 | 348 |

## window

Drawing into a 1280 x 720 framebuffer offscreen. `shapes`: clear, 300 rectangles, 100 lines and 50 filled circles
a frame. `sprites`: clear and 400 sprites of 32 x 32 with alpha a frame. Compiled: 1000 frames; C and Rust draw by
the same rules in plain loops. Interpreters: 20 frames; Node.js, Bun, Lua, LuaJIT and Ruby use the same rules in
plain loops, Python Pillow's ImageDraw and PHP GD, which draw by their own rules and are not compared.

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.10, PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 3.4). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-18, load 16 to 23 (other agents); median of 5 runs.

### window: run time, seconds

<!-- chart: window-run-time unit=" s" title="window: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.0" -->
![window: run time, seconds](../charts/window-run-time.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| shapes, 1000 frames | 🔴 0.292 | 🔴 0.288 | 🟢 **0.233** | 🟢 **0.235** |
| sprites, 1000 frames | 0.824 | 🟢 **0.784** | 0.844 | 🔴 0.892 |

### window: time per frame, ms

<!-- chart: window-per-frame unit=" ms" title="window: time per frame, ms" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.0" -->
![window: time per frame, ms](../charts/window-per-frame.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| shapes | 🔴 0.29 | 🔴 0.29 | 🟢 **0.23** | 0.24 |
| sprites | 0.82 | 🟢 **0.78** | 0.84 | 🔴 0.89 |

### window: peak memory, MB

<!-- chart: window-memory unit=" MB" title="window: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.0" -->
![window: peak memory, MB](../charts/window-memory.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| shapes | 🔴 6.1 | 🔴 6.2 | 🟢 **4.7** | 4.9 |
| sprites | 🔴 5.4 | 🔴 5.4 | 🟢 **4.7** | 4.9 |

### window: size of the program, KB

<!-- chart: window-size unit=" KB" title="window: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.0" -->
![window: size of the program, KB](../charts/window-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| draw | 212 | 304 | 🟢 **33** | 🔴 443 |

### window: size of the source

<!-- chart: window-source unit="" title="window: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.0" -->
![window: size of the source](../charts/window-source.svg)

| | fledge --release | c | rust |
|---|---:|---:|---:|
| lines | 🟢 **36** | 77 | 🔴 111 |
| tokens | 🟢 **391** | 🔴 1309 | 🔴 1342 |

### window, interpreters: run time, seconds

<!-- chart: window-interp-run-time unit=" s" title="window, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.9" -->
![window, interpreters: run time, seconds](../charts/window-interp-run-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| shapes, 20 frames | 0.0302 | 🟢 **0.0168** | 0.0595 | 0.227 | 0.167 | 0.108 | 🔴 1.36 | 0.113 | 1.01 |
| sprites, 20 frames | 0.0392 | 🟢 **0.0268** | 0.0677 | 0.197 | 0.18 | 0.142 | 2.86 | 0.162 | 🔴 5.86 |

### window, interpreters: peak memory, MB

<!-- chart: window-interp-memory unit=" MB" title="window, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.9" -->
![window, interpreters: peak memory, MB](../charts/window-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| shapes | 🟢 **7.7** | 12.0 | 27.9 | 26.8 | 48.6 | 51.6 | 70.0 | 33.9 | 🔴 74.6 |
| sprites | 🟢 **7.7** | 12.0 | 27.2 | 26.6 | 43.2 | 33.1 | 🔴 70.0 | 33.8 | 46.8 |

### window, interpreters: size of the source

<!-- chart: window-interp-source unit="" title="window, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 16.9" -->
![window, interpreters: size of the source](../charts/window-interp-source.svg)

| | fledge interp | python | php | node | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| lines | 36 | 🟢 **25** | 34 | 56 | 🔴 80 | 64 |
| tokens | 🟢 **391** | 471 | 628 | 🔴 1204 | 1130 | 919 |

## terminal

`style`: 1M texts made bold green and a number on blue, then the codes stripped again and the bytes counted.
`progress`: 1M progress bars of 40 cells. C uses snprintf, Rust the colored and strip-ansi-escapes crates; the
interpreters put ANSI codes in strings and strip them with a regex (Lua a pattern).

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.10, PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 3.4). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-18, load 16 to 23 (other agents); median of 5 runs.

### terminal: run time, seconds

<!-- chart: terminal-run-time unit=" s" title="terminal: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.0" -->
![terminal: run time, seconds](../charts/terminal-run-time.svg)

| | fledge --release | fledge | c | rust colored |
|---|---:|---:|---:|---:|
| style, 1M | 0.19 | 0.262 | 🟢 **0.111** | 🔴 1.28 |
| progress, 1M | 0.193 | 🔴 0.213 | 🟢 **0.0922** | 0.181 |

### terminal: peak memory, MB

<!-- chart: terminal-memory unit=" MB" title="terminal: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.0" -->
![terminal: peak memory, MB](../charts/terminal-memory.svg)

| | fledge --release | fledge | c | rust colored |
|---|---:|---:|---:|---:|
| style | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 🔴 3.1 |
| progress | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 🔴 2.2 |

### terminal: size of the program, KB

<!-- chart: terminal-size unit=" KB" title="terminal: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.0" -->
![terminal: size of the program, KB](../charts/terminal-size.svg)

| | fledge --release | fledge | c | rust colored |
|---|---:|---:|---:|---:|
| term | 70 | 145 | 🟢 **33** | 🔴 468 |

### terminal: size of the source

<!-- chart: terminal-source unit="" title="terminal: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.0" -->
![terminal: size of the source](../charts/terminal-source.svg)

| | fledge --release | c | rust colored |
|---|---:|---:|---:|
| lines | 🟢 **16** | 🔴 33 | 19 |
| tokens | 🟢 **134** | 🔴 378 | 283 |

### terminal, interpreters: run time, seconds

<!-- chart: terminal-interp-run-time unit=" s" title="terminal, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0" -->
![terminal, interpreters: run time, seconds](../charts/terminal-interp-run-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| style, 1M | 1.13 | 0.286 | 0.782 | 0.261 | 0.347 | 🟢 **0.149** | 0.873 | 0.692 | 🔴 3.49 |
| progress, 1M | 0.659 | 0.22 | 0.536 | 0.189 | 0.163 | 0.105 | 0.548 | 🟢 **0.0375** | 🔴 1.14 |

### terminal, interpreters: peak memory, MB

<!-- chart: terminal-interp-memory unit=" MB" title="terminal, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0" -->
![terminal, interpreters: peak memory, MB](../charts/terminal-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| style | 4.2 | 7.7 | 10.3 | 23.3 | 🔴 69.3 | 52.5 | 2.3 | 🟢 **1.7** | 22.8 |
| progress | 4.3 | 8.1 | 9.3 | 23.0 | 39.1 | 🔴 49.3 | 2.3 | 🟢 **1.6** | 17.8 |

### terminal, interpreters: size of the source

<!-- chart: terminal-interp-source unit="" title="terminal, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0" -->
![terminal, interpreters: size of the source](../charts/terminal-interp-source.svg)

| | fledge interp | python | php | node | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| lines | 🔴 16 | 🟢 **13** | 14 | 🟢 **13** | 🟢 **13** | 14 |
| tokens | 🟢 **134** | 203 | 🔴 253 | 241 | 216 | 195 |

## crypto

Workloads: hash: SHA-256 and BLAKE2b of 64 MB, four times; password: Argon2id (t=2, 64 MB) of 8 passwords, each checked twice; sign: Ed25519 sign and two verifies of 20,000 messages; encrypt: XChaCha20-Poly1305 of 64 MB in pieces of 1 MB and back. Fledge and C call libsodium; Rust uses the RustCrypto crates (sha2 uses the SHA instructions of ARM, which libsodium does not); Python hashlib; PHP its sodium extension; Node and Ruby OpenSSL. A language without a usual library for a workload (Python, Node and Ruby for Argon2, Lua for all of them) has no value there.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: crypto-time unit=" s" title="crypto: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Compiled: run time, seconds](../charts/crypto-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| encrypt | 🔴 0.322 | 🔴 0.32 | 0.281 | 🟢 **0.265** |
| hash | 🔴 0.964 | 🔴 0.978 | 🟢 **0.833** | 🔴 0.949 |
| password | 🔴 1.42 | 🔴 1.43 | 🟢 **1.31** | 🔴 1.43 |
| sign | 🔴 1.69 | 🔴 1.68 | 🟢 **1.29** | 🔴 1.71 |

### Interpreters: run time, seconds

<!-- chart: crypto-interp-time unit=" s" title="crypto: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Interpreters: run time, seconds](../charts/crypto-interp-time.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| encrypt | 🔴 0.402 | 🔴 0.404 | – | 🟢 **0.358** | – | – |
| hash | 1.04 | 1.06 | 🟢 **0.423** | 🔴 1.19 | – | – |
| password | 1.47 | 1.5 | – | 1.47 | – | – |
| sign | 🟢 **1.8** | 🟢 **1.79** | – | 🟢 **1.75** | 🔴 3.96 | 3.77 |

### Compiled: peak memory, MB

<!-- chart: crypto-memory unit=" MB" title="crypto: Compiled: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Compiled: peak memory, MB](../charts/crypto-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| encrypt | 🔴 522 | 🔴 522 | 102 | 🟢 **67.4** |
| hash | 🔴 129 | 🔴 129 | 🟢 **65.6** | 🟢 **65.3** |
| password | 🔴 68 | 🔴 68 | 🟢 **65.9** | 🟢 **67.8** |
| sign | 🟢 **1.42** | 1.47 | 🔴 2.22 | 🟢 **1.38** |

### Interpreters: peak memory, MB

<!-- chart: crypto-interp-memory unit=" MB" title="crypto: Interpreters: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Interpreters: peak memory, MB](../charts/crypto-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| encrypt | 🔴 525 | 🔴 528 | – | 🟢 **92** | – | – |
| hash | 🔴 132 | 🔴 136 | 🟢 **75.8** | 86.9 | – | – |
| password | 🟢 **70.4** | 74.1 | – | 🔴 89 | – | – |
| sign | 🟢 **4.56** | 8.2 | – | 23 | 🔴 59.5 | 25 |

### Compiled: size of the program, KB

<!-- chart: crypto-size unit=" KB" title="crypto: Compiled: size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Compiled: size of the program, KB](../charts/crypto-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| encrypt | 53 | 146 | 🔴 448 | 🟢 **34** |
| hash | 52 | 146 | 🔴 461 | 🟢 **33** |
| password | 52 | 146 | 🔴 501 | 🟢 **33** |
| sign | 52 | 146 | 🔴 519 | 🟢 **33** |

### Compiled: source tokens

<!-- chart: crypto-compiled-tokens unit="" title="crypto: Compiled: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Compiled: source tokens](../charts/crypto-compiled-tokens.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| encrypt | 🟢 **113** | 223 | 🔴 329 |
| hash | 🟢 **70** | 163 | 🔴 228 |
| password | 🟢 **82** | 213 | 🔴 231 |
| sign | 🟢 **94** | 131 | 🔴 222 |

### Compiled: source lines

<!-- chart: crypto-compiled-lines unit="" title="crypto: Compiled: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Compiled: source lines](../charts/crypto-compiled-lines.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| encrypt | 🟢 **16** | 19 | 🔴 30 |
| hash | 🟢 **12** | 15 | 🔴 22 |
| password | 🟢 **12** | 16 | 🔴 18 |
| sign | 🟢 **13** | 14 | 🔴 20 |

### Interpreters: source tokens

<!-- chart: crypto-interp-tokens unit="" title="crypto: Interpreters: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Interpreters: source tokens](../charts/crypto-interp-tokens.svg)

| | fledge | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|
| encrypt | 🟢 **113** | – | 🔴 181 | – | – |
| hash | 🔴 70 | 🟢 **65** | 🔴 72 | – | – |
| password | 🟢 **82** | – | 🔴 117 | – | – |
| sign | 94 | – | 🔴 126 | 117 | 🟢 **77** |

### Interpreters: source lines

<!-- chart: crypto-interp-lines unit="" title="crypto: Interpreters: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Interpreters: source lines](../charts/crypto-interp-lines.svg)

| | fledge | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|
| encrypt | 🔴 16 | – | 🟢 **11** | – | – |
| hash | 🔴 12 | 7 | 🟢 **6** | – | – |
| password | 🔴 12 | – | 🟢 **7** | – | – |
| sign | 🔴 13 | – | 10 | 🟢 **9** | 🟢 **9** |

## zip

Workloads: compress: gzip (level 6) of a 32 MB web server log and back; decompress: a .gz of that log, then count the lines with status 404; archive: 2,000 files of 4 KB into a zip archive and all read back. Fledge and C call zlib and libzip; Rust uses flate2 (miniz_oxide) and the zip crate; Python gzip and zipfile; PHP zlib and ZipArchive; Node and Ruby zlib (they have no zip archives without packages). Lua has no zlib without packages.

ASM: `fledge --release no-asm` is the same program with `FLEDGE_NO_ASM=1`, so without the hand-written vector code (NEON here; SSE2/AVX2 on x86-64; src/runtime.c "simd"). decompress gains from it: `split` finds `" 404 "` with a vector memmem (first and last byte compared at 32 places at once) instead of the C library's memmem, 0.060 -> 0.032 s.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: zip-time unit=" s" title="zip: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 7; best of 5 runs" -->
![zip: Compiled: run time, seconds](../charts/zip-time.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| archive | 0.113 | 🔴 0.116 | 🔴 0.114 | 🔴 0.117 | 🟢 **0.107** |
| compress | 🟢 **0.338** | 0.34 | 0.339 | 🔴 0.355 | 🟢 **0.328** |
| decompress | 🟢 **0.0324** | 🔴 0.06 | 0.0338 | 🔴 0.0612 | 0.0369 |

### Interpreters: run time, seconds

<!-- chart: zip-interp-time unit=" s" title="zip: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 7; best of 5 runs" -->
![zip: Interpreters: run time, seconds](../charts/zip-interp-time.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| archive | 🔴 0.254 | 🔴 0.255 | 🟢 **0.151** | 0.157 | – | – |
| compress | 🔴 0.478 | 🔴 0.479 | 🟢 **0.353** | 0.399 | 0.39 | 🔴 0.486 |
| decompress | 0.172 | 0.172 | 🟢 **0.0642** | 0.0854 | 0.103 | 🔴 0.187 |

### Compiled: peak memory, MB

<!-- chart: zip-memory unit=" MB" title="zip: Compiled: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 7; best of 5 runs" -->
![zip: Compiled: peak memory, MB](../charts/zip-memory.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| archive | 🔴 61 | 🔴 61.9 | 🔴 61.4 | 40.6 | 🟢 **13.6** |
| compress | 🔴 146 | 🔴 146 | 🔴 146 | 78.5 | 🟢 **69.5** |
| decompress | 🔴 122 | 🔴 122 | 🔴 122 | 45.9 | 🟢 **37.3** |

### Interpreters: peak memory, MB

<!-- chart: zip-interp-memory unit=" MB" title="zip: Interpreters: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 7; best of 5 runs" -->
![zip: Interpreters: peak memory, MB](../charts/zip-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| archive | 🔴 73.5 | 🔴 71.9 | 🟢 **48.7** | 🔴 74 | – | – |
| compress | 150 | 🔴 157 | 114 | 122 | 138 | 🟢 **103** |
| decompress | 126 | 🔴 134 | 79.8 | 90.1 | 🔴 138 | 🟢 **67.2** |

### Compiled: size of the program, KB

<!-- chart: zip-size unit=" KB" title="zip: Compiled: size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 7; best of 5 runs" -->
![zip: Compiled: size of the program, KB](../charts/zip-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| archive | 165 | 165 | 🔴 775 | 🟢 **34** |
| compress | 163 | 164 | 🔴 535 | 🟢 **34** |
| decompress | 163 | 164 | 🔴 498 | 🟢 **33** |

### Compiled: source tokens

<!-- chart: zip-compiled-tokens unit="" title="zip: Compiled: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Compiled: source tokens](../charts/zip-compiled-tokens.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| archive | 🟢 **150** | 264 | 🔴 395 |
| compress | 🟢 **47** | 146 | 🔴 403 |
| decompress | 🟢 **47** | 103 | 🔴 353 |

### Compiled: source lines

<!-- chart: zip-compiled-lines unit="" title="zip: Compiled: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 7; best of 5 runs" -->
![zip: Compiled: source lines](../charts/zip-compiled-lines.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| archive | 🟢 **17** | 23 | 🔴 37 |
| compress | 🟢 **7** | 12 | 🔴 37 |
| decompress | 🟢 **6** | 9 | 🔴 36 |

### Interpreters: source tokens

<!-- chart: zip-interp-tokens unit="" title="zip: Interpreters: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Interpreters: source tokens](../charts/zip-interp-tokens.svg)

| | fledge | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|
| archive | 150 | 🟢 **136** | 🔴 171 | – | – |
| compress | 🟢 **47** | 52 | 53 | 🔴 76 | 55 |
| decompress | 47 | 40 | 🟢 **38** | 🔴 66 | 🟢 **39** |

### Interpreters: source lines

<!-- chart: zip-interp-lines unit="" title="zip: Interpreters: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 7; best of 5 runs" -->
![zip: Interpreters: source lines](../charts/zip-interp-lines.svg)

| | fledge | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|
| archive | 🔴 17 | 🟢 **13** | 🟢 **13** | – | – |
| compress | 🔴 7 | 5 | 🟢 **3** | 5 | 5 |
| decompress | 🔴 6 | 4 | 🟢 **2** | 4 | 4 |

## sqlite

Workloads: insert: 200,000 inserts with parameters in one transaction into a new file; query: all 200,000 rows of a table read five times; lookup: 100,000 rows read by primary key. Fledge, C and Rust (rusqlite) use SQLite 3.54 of Homebrew; Python, PHP and Node (node:sqlite) the SQLite built into them. Lua and Ruby have no SQLite without packages. Fledge's `sqlite.rows` gives all rows of a query at once, as `[[sqlite.Value]]`, so query keeps 200,000 rows in memory (140 MB) where C and Rust read one row at a time. C# uses Microsoft.Data.Sqlite 10.0 with its bundled SQLite (e_sqlite3; the 1.5 MB library is not in the size, as the system SQLite of C and Rust is not); Java and Kotlin JDBC with xerial sqlite-jdbc 3.51 (its own SQLite, the jar not in the size; Kotlin's jar holds the Kotlin library); Go database/sql with mattn/go-sqlite3 1.14 (cgo, SQLite compiled in); Swift the SQLite3 C API of the macOS SDK (the system SQLite); Zig the C API of Homebrew's SQLite (`zig translate-c`), binding the name with SQLITE_STATIC because translate-c cannot express SQLITE_TRANSIENT.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: sqlite-time unit=" s" title="sqlite: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Compiled: run time, seconds](../charts/sqlite-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| insert | 🟢 **0.0808** | 🔴 0.0851 | 🟢 **0.0811** | 🔴 0.0833 |
| lookup | 🔴 0.544 | 🔴 0.536 | 🟢 **0.516** | 🟢 **0.525** |
| query | 0.198 | 🔴 0.212 | 0.13 | 🟢 **0.104** |

### Interpreters: run time, seconds

<!-- chart: sqlite-interp-time unit=" s" title="sqlite: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Interpreters: run time, seconds](../charts/sqlite-interp-time.svg)

| | fledge interp | fledge run | python | php | node |
|---|---:|---:|---:|---:|---:|
| insert | 🔴 0.256 | 🟢 **0.126** | 0.202 | 0.167 | 0.185 |
| lookup | 0.708 | 🟢 **0.641** | 🟢 **0.64** | 🔴 0.994 | 🟢 **0.644** |
| query | 0.728 | 🟢 **0.255** | 0.522 | 0.292 | 🔴 1.14 |

### Compiled: peak memory, MB

<!-- chart: sqlite-memory unit=" MB" title="sqlite: Compiled: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Compiled: peak memory, MB](../charts/sqlite-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| insert | 30.9 | 🔴 33.9 | 5.78 | 🟢 **4.83** |
| lookup | 🔴 21.9 | 🔴 21.9 | 4.59 | 🟢 **4.3** |
| query | 🔴 140 | 🔴 140 | 5.44 | 🟢 **4.31** |

### Interpreters: peak memory, MB

<!-- chart: sqlite-interp-memory unit=" MB" title="sqlite: Interpreters: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Interpreters: peak memory, MB](../charts/sqlite-interp-memory.svg)

| | fledge interp | fledge run | python | php | node |
|---|---:|---:|---:|---:|---:|
| insert | 37.1 | 40.5 | 🟢 **13.7** | 26.4 | 🔴 46.2 |
| lookup | 25.3 | 28.7 | 🟢 **13.5** | 26.1 | 🔴 49.2 |
| query | 🔴 143 | 🔴 146 | 🟢 **13.1** | 26.1 | 60.2 |

### Compiled: size of the program, KB

<!-- chart: sqlite-size unit=" KB" title="sqlite: Compiled: size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Compiled: size of the program, KB](../charts/sqlite-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| insert | 72 | 146 | 🔴 473 | 🟢 **34** |
| lookup | 71 | 146 | 🔴 471 | 🟢 **33** |
| query | 71 | 146 | 🔴 474 | 🟢 **33** |

### Compiled: source tokens

<!-- chart: sqlite-compiled-tokens unit="" title="sqlite: Compiled: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Compiled: source tokens](../charts/sqlite-compiled-tokens.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| insert | 🟢 **178** | 227 | 🔴 387 |
| lookup | 🟢 **103** | 132 | 🔴 209 |
| query | 🟢 **133** | 213 | 🔴 240 |

### Compiled: source lines

<!-- chart: sqlite-compiled-lines unit="" title="sqlite: Compiled: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Compiled: source lines](../charts/sqlite-compiled-lines.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| insert | 🟢 **15** | 18 | 🔴 30 |
| lookup | 🟢 **11** | 12 | 🔴 20 |
| query | 🟢 **17** | 🟢 **17** | 🔴 24 |

### Interpreters: source tokens

<!-- chart: sqlite-interp-tokens unit="" title="sqlite: Interpreters: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Interpreters: source tokens](../charts/sqlite-interp-tokens.svg)

| | fledge | python | php | node |
|---|---:|---:|---:|---:|
| insert | 178 | 🟢 **137** | 🔴 202 | 168 |
| lookup | 103 | 🟢 **71** | 🔴 112 | 88 |
| query | 🔴 133 | 🟢 **94** | 🔴 134 | 126 |

### Interpreters: source lines

<!-- chart: sqlite-interp-lines unit="" title="sqlite: Interpreters: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Interpreters: source lines](../charts/sqlite-interp-lines.svg)

| | fledge | python | php | node |
|---|---:|---:|---:|---:|
| insert | 🔴 15 | 🟢 **10** | 🔴 15 | 🟢 **10** |
| lookup | 🔴 11 | 🟢 **6** | 9 | 🟢 **6** |
| query | 🔴 17 | 12 | 🟢 **11** | 14 |

## postgres

Workloads against a PostgreSQL 17 server of the benchmark's own on a Unix socket (fsync off): insert: 20,000 inserts with parameters in one transaction; query: all 50,000 rows of a table read four times; lookup: 20,000 rows read by primary key. Fledge and C use libpq, Rust the postgres crate, PHP its pgsql extension; Python, Node, Lua and Ruby have no PostgreSQL driver without packages.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: postgres-time unit=" s" title="postgres: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Compiled: run time, seconds](../charts/postgres-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| insert | 0.395 | 0.383 | 🔴 0.787 | 🟢 **0.359** |
| lookup | 0.4 | 0.412 | 🔴 0.816 | 🟢 **0.383** |
| query | 0.0706 | 🔴 0.0738 | 🟢 **0.0564** | 🟢 **0.0563** |

### Interpreters: run time, seconds

<!-- chart: postgres-interp-time unit=" s" title="postgres: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Interpreters: run time, seconds](../charts/postgres-interp-time.svg)

| | fledge interp | fledge run | php |
|---|---:|---:|---:|
| insert | 🔴 0.555 | 0.478 | 🟢 **0.431** |
| lookup | 🔴 0.526 | 0.481 | 🟢 **0.442** |
| query | 🔴 0.285 | 0.159 | 🟢 **0.127** |

### Compiled: peak memory, MB

<!-- chart: postgres-memory unit=" MB" title="postgres: Compiled: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Compiled: peak memory, MB](../charts/postgres-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| insert | 🔴 7.67 | 🔴 7.61 | 4.56 | 🟢 **4.2** |
| lookup | 🔴 10.1 | 🔴 9.89 | 🟢 **4.5** | 5.08 |
| query | 🔴 47.4 | 🔴 46.1 | 30 | 🟢 **13.1** |

### Interpreters: peak memory, MB

<!-- chart: postgres-interp-memory unit=" MB" title="postgres: Interpreters: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Interpreters: peak memory, MB](../charts/postgres-interp-memory.svg)

| | fledge interp | fledge run | php |
|---|---:|---:|---:|
| insert | 🟢 **13.3** | 17.5 | 🔴 23.4 |
| lookup | 🟢 **15.2** | 18.9 | 🔴 24 |
| query | 52.8 | 🔴 55.1 | 🟢 **37** |

### Compiled: size of the program, KB

<!-- chart: postgres-size unit=" KB" title="postgres: Compiled: size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Compiled: size of the program, KB](../charts/postgres-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| insert | 72 | 145 | 🔴 1456 | 🟢 **34** |
| lookup | 71 | 145 | 🔴 1398 | 🟢 **33** |
| query | 71 | 145 | 🔴 1398 | 🟢 **34** |

### Compiled: source tokens

<!-- chart: postgres-compiled-tokens unit="" title="postgres: Compiled: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Compiled: source tokens](../charts/postgres-compiled-tokens.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| insert | 🟢 **181** | 235 | 🔴 501 |
| lookup | 🟢 **108** | 161 | 🔴 290 |
| query | 🟢 **136** | 212 | 🔴 331 |

### Compiled: source lines

<!-- chart: postgres-compiled-lines unit="" title="postgres: Compiled: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Compiled: source lines](../charts/postgres-compiled-lines.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| insert | 🟢 **13** | 15 | 🔴 38 |
| lookup | 🟢 **11** | 14 | 🔴 27 |
| query | 🟢 **17** | 19 | 🔴 30 |

### Interpreters: source tokens

<!-- chart: postgres-interp-tokens unit="" title="postgres: Interpreters: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Interpreters: source tokens](../charts/postgres-interp-tokens.svg)

| | fledge | php |
|---|---:|---:|
| insert | 181 | 182 |
| lookup | 🔴 108 | 🟢 **99** |
| query | 🟢 **136** | 🔴 150 |

### Interpreters: source lines

<!-- chart: postgres-interp-lines unit="" title="postgres: Interpreters: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Interpreters: source lines](../charts/postgres-interp-lines.svg)

| | fledge | php |
|---|---:|---:|
| insert | 🔴 13 | 🟢 **8** |
| lookup | 🔴 11 | 🟢 **5** |
| query | 🔴 17 | 🟢 **12** |


## Input and output: json, config, fs, process, log, cli

Each language with its usual library for the task; a dash means none comes with it (no JSON or TOML in Lua, no
folders in Lua, TOML only in Python 3.11+ and Bun, no help text in Node). Python is 3.15, Ruby 4.0, PHP 8.6,
Node 22, Bun 1.4, Lua 5.5, LuaJIT 2.1, rustc 1.99.1. The load average was 18–19 during these runs (other agents
were building), so differences under ~10% mean little.

## json

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs. 10.5 MB, an array of 32,000 user records (gen.py). parse: into dynamic values, then sums. read: straight into structs (json.read([User], text), serde derive; classes or structs filled from parsed values in the interpreters). write: read into structs, then write compact JSON. Lua has no JSON library.

### Compiled: run time, seconds

<!-- chart: json-time unit=" s" title="json: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![json: run time, compiled](../charts/json-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **0.0395** | 0.0598 | 🔴 0.0737 |
| read | 🟢 **0.0271** | 🔴 0.0482 | 0.0325 |
| write | 0.0537 | 🔴 0.0889 | 🟢 **0.0403** |

### Compiled: peak memory, MB

<!-- chart: json-memory unit=" MB" title="json: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![json: peak memory, compiled](../charts/json-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 67.0 | 67.1 | 68.1 |
| read | 🔴 33.5 | 🔴 33.5 | 🟢 **26.2** |
| write | 🔴 77.5 | 🔴 77.5 | 🟢 **34.2** |

### Compiled: size of the program, KB

<!-- chart: json-size unit=" KB" title="json: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![json: program size](../charts/json-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 183 | 🟢 **145** | 🔴 485 |
| read | 200 | 🟢 **162** | 🔴 545 |
| write | 202 | 🟢 **162** | 🔴 546 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: json-interp-time unit=" s" title="json: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![json: run time, interpreters](../charts/json-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| parse | 🔴 0.455 | 0.0653 | 0.107 | 0.105 | 0.106 | 🟢 **0.0392** | 0.108 |
| read | 🔴 0.414 | 0.0577 | 0.191 | 0.121 | 0.106 | 🟢 **0.0383** | 0.143 |
| write | 🔴 0.656 | 0.105 | 0.329 | 0.135 | 0.127 | 🟢 **0.0501** | 0.194 |

### Interpreters: peak memory, MB

<!-- chart: json-interp-memory unit=" MB" title="json: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs" -->
![json: peak memory, interpreters](../charts/json-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| parse | 71.0 | 78.7 | 66.5 | 93.3 | 🔴 101.5 | 🟢 **61.8** | 65.9 |
| read | 🟢 **38.7** | 46.4 | 76.3 | 94.3 | 🔴 103.2 | 72.7 | 81.2 |
| write | 🟢 **83.5** | 92.1 | 93.0 | 102.3 | 🔴 117.6 | 88.3 | 110.7 |

### Size of the source: lines / tokens

| | fledge | rust | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|---:|
| parse | 22 / 166 | 10 / 194 | 4 / 78 | 9 / 102 | 8 / 88 | 3 / 80 |
| read | 23 / 142 | 29 / 254 | 24 / 164 | 22 / 230 | 28 / 222 | 8 / 164 |
| write | 21 / 97 | 25 / 195 | 25 / 178 | 16 / 184 | 23 / 192 | 8 / 158 |

## config

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.9; median of 3 runs. toml: 2.5 MB of TOML, 20,000 [[servers]] tables, into structs (config.read, the toml crate with serde, tomllib, Bun.TOML; PHP, Node, Ruby and Lua have no TOML reader). env: a .env file of 200,000 variables (config.parse_env, dotenvy; a 15-line loop in the others, which have no .env reader that returns the values).

### Compiled: run time, seconds

<!-- chart: config-time unit=" s" title="config: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.9; median of 3 runs" -->
![config: run time, compiled](../charts/config-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| env | 🟢 **0.0286** | 0.0375 | 🔴 0.141 |
| toml | 🟢 **0.0406** | 🔴 0.0616 | 0.0569 |

### Compiled: peak memory, MB

<!-- chart: config-memory unit=" MB" title="config: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.9; median of 3 runs" -->
![config: peak memory, compiled](../charts/config-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| env | 🔴 38.1 | 🔴 38.1 | 🟢 **36.2** |
| toml | 🟢 **63.4** | 🟢 **63.8** | 🔴 138.3 |

### Compiled: size of the program, KB

<!-- chart: config-size unit=" KB" title="config: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.9; median of 3 runs" -->
![config: program size](../charts/config-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| env | 239 | 🟢 **179** | 🔴 467 |
| toml | 258 | 🟢 **179** | 🔴 668 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: config-interp-time unit=" s" title="config: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.9; median of 3 runs" -->
![config: run time, interpreters](../charts/config-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| env | 0.261 | 🟢 **0.045** | 0.136 | 0.097 | 0.151 | 0.0637 | 🔴 0.605 | 0.556 | 0.38 |
| toml | 🔴 0.504 | 0.0744 | 0.445 | – | – | 🟢 **0.0474** | – | – | – |

### Interpreters: peak memory, MB

<!-- chart: config-interp-memory unit=" MB" title="config: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.9; median of 3 runs" -->
![config: peak memory, interpreters](../charts/config-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| env | 🟢 **42.3** | 54.2 | 51.0 | 69.7 | 🔴 136.8 | 103.5 | 46.3 | 🟢 **41.3** | 83.5 |
| toml | 71.1 | 82.2 | 🟢 **44.7** | – | – | 🔴 92.2 | – | – | – |

### Size of the source: lines / tokens

| | fledge | rust | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| env | 7 / 74 | 11 / 110 | 15 / 172 | 22 / 251 | 15 / 252 | 16 / 278 | 11 / 176 |
| toml | 25 / 146 | 33 / 275 | 5 / 84 | – | 8 / 88 | – | – |

## fs

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.3; median of 3 runs. A tree of 20,000 files of 0-2,000 bytes in 200 folders. walk: every file and its size (fs.walk and fs.info, walkdir, nftw in C, os.walk, readdirSync recursive, RecursiveDirectoryIterator, Find). copy: copy the tree, count the copies, remove them. Lua has no folder functions.

### Compiled: run time, seconds

<!-- chart: fs-time unit=" s" title="fs: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.3; median of 3 runs" -->
![fs: run time, compiled](../charts/fs-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| copy | 🟢 **3.72** | 🟢 **3.65** | 🔴 4.31 | – |
| walk | 0.0738 | 🔴 0.0794 | 🔴 0.08 | 🟢 **0.0316** |

### Compiled: peak memory, MB

<!-- chart: fs-memory unit=" MB" title="fs: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.3; median of 3 runs" -->
![fs: peak memory, compiled](../charts/fs-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| copy | 🔴 6.8 | 🔴 6.9 | 🟢 **3.2** | – |
| walk | 🔴 6.2 | 5.7 | 2.7 | 🟢 **2.1** |

### Compiled: size of the program, KB

<!-- chart: fs-size unit=" KB" title="fs: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.3; median of 3 runs" -->
![fs: program size](../charts/fs-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| copy | 163 | 🟢 **145** | 🔴 488 | – |
| walk | 162 | 145 | 🔴 469 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: fs-interp-time unit=" s" title="fs: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.3; median of 3 runs" -->
![fs: run time, interpreters](../charts/fs-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| copy | 3.7 | 3.69 | 🔴 5.47 | 4.2 | 4.72 | 🟢 **1.27** | 4.96 |
| walk | 0.0893 | 🟢 **0.0827** | 0.117 | 0.139 | 🔴 0.236 | 0.1 | 0.201 |

### Interpreters: peak memory, MB

<!-- chart: fs-interp-memory unit=" MB" title="fs: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.3; median of 3 runs" -->
![fs: peak memory, interpreters](../charts/fs-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| copy | 🟢 **9.7** | 14.5 | 15.1 | 27.9 | 🔴 55.6 | 35.8 | 25.2 |
| walk | 🟢 **9.0** | 14.4 | 11.3 | 23.5 | 🔴 50.7 | 34.6 | 18.8 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| copy | 7 / 61 | 17 / 253 | – | 5 / 66 | 22 / 253 | 5 / 101 | 5 / 66 |
| walk | 9 / 70 | 12 / 127 | 19 / 153 | 7 / 68 | 11 / 94 | 11 / 114 | 9 / 63 |

## process

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.8; median of 3 runs. spawn: run echo 1,000 times and keep its output. capture: run cat on a 20 MB file 10 times and keep the output (process.run, std::process::Command, subprocess, spawnSync, proc_open, io.popen, Open3). Starting a process costs about 2 ms on macOS for everyone.

### Compiled: run time, seconds

<!-- chart: process-time unit=" s" title="process: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.8; median of 3 runs" -->
![process: run time, compiled](../charts/process-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| capture | 🟢 **0.149** | 0.156 | 🔴 0.174 |
| spawn | 2.38 | 2.39 | 2.4 |

### Compiled: peak memory, MB

<!-- chart: process-memory unit=" MB" title="process: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.8; median of 3 runs" -->
![process: peak memory, compiled](../charts/process-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| capture | 🔴 278.0 | 🔴 278.0 | 🟢 **90.2** |
| spawn | 🔴 3.1 | 🔴 3.1 | 🟢 **3.0** |

### Compiled: size of the program, KB

<!-- chart: process-size unit=" KB" title="process: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.8; median of 3 runs" -->
![process: program size](../charts/process-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| capture | 🟢 **145** | 🟢 **145** | 🔴 468 |
| spawn | 🟢 **145** | 🟢 **145** | 🔴 466 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: process-interp-time unit=" s" title="process: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.8; median of 3 runs" -->
![process: run time, interpreters](../charts/process-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| capture | 0.159 | 0.155 | 0.237 | 0.195 | 0.175 | 🟢 **0.0975** | 0.146 | 0.221 | 🔴 0.461 |
| spawn | 2.42 | 2.37 | 🔴 3.34 | 2.43 | 2.77 | 🟢 **1.63** | 3.21 | 🔴 3.31 | 2.65 |

### Interpreters: peak memory, MB

<!-- chart: process-interp-memory unit=" MB" title="process: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.8; median of 3 runs" -->
![process: peak memory, interpreters](../charts/process-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| capture | 🔴 272.4 | 🔴 277.5 | 124.6 | 🟢 **49.7** | 180.4 | 263.4 | 98.8 | 65.1 | 117.4 |
| spawn | 5.5 | 9.8 | 17.2 | 23.4 | 🔴 46.8 | 39.8 | 🟢 **3.2** | 3.4 | 28.4 |

### Size of the source: lines / tokens

| | fledge | rust | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| capture | 8 / 58 | 9 / 108 | 2 / 50 | 13 / 147 | 4 / 78 | 7 / 61 | 2 / 41 |
| spawn | 8 / 53 | 8 / 83 | 2 / 43 | 13 / 144 | 4 / 64 | 7 / 49 | 2 / 40 |

## log

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.3; median of 3 runs. text: 200,000 messages with a field to a file, a quarter below the level. jsonl: 200,000 messages as JSON lines (log; log with simplelog and with a small serde_json logger; logging, error_log, Logger; Node has no logger: a write per line). All write each line at once. simplelog spends most of its time finding the local time zone for each line.

### Compiled: run time, seconds

<!-- chart: log-time unit=" s" title="log: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.3; median of 3 runs" -->
![log: run time, compiled](../charts/log-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| jsonl | 🟢 **0.414** | 🟢 **0.407** | 🔴 0.713 |
| text | 0.298 | 🟢 **0.281** | 🔴 2.48 |

### Compiled: peak memory, MB

<!-- chart: log-memory unit=" MB" title="log: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.3; median of 3 runs" -->
![log: peak memory, compiled](../charts/log-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| jsonl | 🔴 64.6 | 🔴 64.6 | 🟢 **15.9** |
| text | 🔴 38.4 | 🔴 38.4 | 🟢 **7.7** |

### Compiled: size of the program, KB

<!-- chart: log-size unit=" KB" title="log: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.3; median of 3 runs" -->
![log: program size](../charts/log-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| jsonl | 200 | 🟢 **163** | 🔴 486 |
| text | 200 | 🟢 **163** | 🔴 487 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: log-interp-time unit=" s" title="log: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.3; median of 3 runs" -->
![log: run time, interpreters](../charts/log-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| jsonl | 0.644 | 🟢 **0.429** | 1.81 | 🔴 7.04 | 0.636 | 🟢 **0.419** | 0.82 |
| text | 0.382 | 🟢 **0.312** | 1.21 | 🔴 5.19 | 0.442 | 🟢 **0.304** | 0.773 |

### Interpreters: peak memory, MB

<!-- chart: log-interp-memory unit=" MB" title="log: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.3; median of 3 runs" -->
![log: peak memory, interpreters](../charts/log-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| jsonl | 68.5 | 75.8 | 🟢 **16.1** | 67.4 | 🔴 127.3 | 75.7 | 20.0 |
| text | 42.2 | 49.6 | 🟢 **15.8** | 44.9 | 🔴 83.6 | 58.7 | 21.7 |

### Size of the source: lines / tokens

| | fledge | rust | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|---:|
| jsonl | 11 / 101 | 25 / 376 | 14 / 177 | 8 / 172 | 8 / 145 | 9 / 140 |
| text | 14 / 116 | 15 / 194 | 11 / 132 | 20 / 228 | 14 / 201 | 13 / 97 |

## cli

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.1; median of 3 runs. parse: 100,000 command lines against 8 options (cli.parse_args, clap with derive, argparse, util.parseArgs, OptionParser). help: declare the options and make the --help text, 20,000 times (Node has no help text).

### Compiled: run time, seconds

<!-- chart: cli-time unit=" s" title="cli: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.1; median of 3 runs" -->
![cli: run time, compiled](../charts/cli-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| help | 🟢 **0.0277** | 0.0318 | 🔴 0.44 |
| parse | 🟢 **0.0338** | 0.0498 | 🔴 1.05 |

### Compiled: peak memory, MB

<!-- chart: cli-memory unit=" MB" title="cli: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.1; median of 3 runs" -->
![cli: peak memory, compiled](../charts/cli-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| help | 🔴 62.0 | 🔴 62.6 | 🟢 **3.6** |
| parse | 🔴 89.1 | 🔴 89.0 | 🟢 **3.7** |

### Compiled: size of the program, KB

<!-- chart: cli-size unit=" KB" title="cli: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.1; median of 3 runs" -->
![cli: program size](../charts/cli-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| help | 161 | 🟢 **144** | 🔴 629 |
| parse | 181 | 🟢 **145** | 🔴 787 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: cli-interp-time unit=" s" title="cli: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.1; median of 3 runs" -->
![cli: run time, interpreters](../charts/cli-interp-time.svg)

| | fledge interp | fledge run | python | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|
| help | 0.128 | 🟢 **0.0385** | 🔴 4.06 | – | – | 1.8 |
| parse | 0.204 | 🟢 **0.0577** | 1.36 | 0.337 | 0.177 | 🔴 1.45 |

### Interpreters: peak memory, MB

<!-- chart: cli-interp-memory unit=" MB" title="cli: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.1; median of 3 runs" -->
![cli: peak memory, interpreters](../charts/cli-interp-memory.svg)

| | fledge interp | fledge run | python | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|
| help | 66.3 | 🔴 72.4 | 19.0 | – | – | 🟢 **17.5** |
| parse | 92.1 | 🔴 98.8 | 🟢 **14.5** | 47.5 | 36.0 | 17.7 |

### Size of the source: lines / tokens

| | fledge | rust | python | js | ruby |
|---|---:|---:|---:|---:|---:|
| help | 17 / 228 | 29 / 212 | 14 / 265 | – | 15 / 206 |
| parse | 27 / 405 | 31 / 365 | 18 / 372 | 17 / 314 | 21 / 417 |


## collections

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.8; median of 3 runs. One workload per structure, keys from the same seeded generator in every language (x = x * 48271 % 2147483647). set: 2M adds, 2M lookups, 500k removes of ints below 1M. deque: 10M push_back, 3.3M push_front, 5M pop_front, 2M pop_back. heap: 2M pushes, a pop after every second, then all popped. sorted_map: 500k sets, 500k gets, 100k removes, 10k ranges of 1000, then all keys in order. counter: 5M ints below 100k, the 5 most common. lru: capacity 50k, 3M gets of keys below 100k, put on a miss. Rust: std HashSet (SipHash), VecDeque, BinaryHeap, BTreeMap, HashMap, and an LRU in Vecs as in Fledge (std has none). C++: unordered_set, deque, priority_queue, map, unordered_map, list + unordered_map. Interpreters: their own structure (Python set, deque, heapq, Counter, OrderedDict; PHP arrays, SplDoublyLinkedList, SplMinHeap; JS Set, Map; Lua tables; Ruby Set, Array, Hash); none of them has a sorted map, and JS, Lua have no deque or heap. JS has no LRU: the Map idiom (delete, set, keys().next()) took 24 s in Node and was left out.

### Compiled: run time, seconds

<!-- chart: collections-time unit=" s" title="collections: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.8; median of 3 runs" -->
![collections: run time, compiled](../charts/collections-time.svg)

| | fledge --release | fledge | rust | c++ |
|---|---:|---:|---:|---:|
| counter | 0.0387 | 🔴 0.0577 | 0.0524 | 🟢 **0.0342** |
| deque | 🟢 **0.0341** | 🔴 0.0616 | 🟢 **0.0336** | 0.0379 |
| heap | 0.129 | 🔴 0.155 | 🟢 **0.123** | 0.147 |
| lru | 🟢 **0.0893** | 0.118 | 0.125 | 🔴 0.367 |
| set | 🟢 **0.0645** | 0.0958 | 0.0865 | 🔴 0.272 |
| sorted_map | 🟢 **0.123** | 0.141 | 0.138 | 🔴 0.392 |

### Compiled: peak memory, MB

<!-- chart: collections-memory unit=" MB" title="collections: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.8; median of 3 runs" -->
![collections: peak memory, compiled](../charts/collections-memory.svg)

| | fledge --release | fledge | rust | c++ |
|---|---:|---:|---:|---:|
| counter | 🔴 7.8 | 🔴 7.8 | 🟢 **4.2** | 7.2 |
| deque | 🔴 65.2 | 🔴 65.3 | 38.4 | 🟢 **25.9** |
| heap | 6.3 | 6.3 | 🟢 **5.3** | 🔴 9.1 |
| lru | 🟢 **6.5** | 🟢 **6.5** | 7.2 | 🔴 26.8 |
| set | 17.2 | 17.2 | 🟢 **11.6** | 🔴 53.7 |
| sorted_map | 🔴 21.8 | 🔴 21.9 | 🟢 **8.8** | 🔴 22.1 |

### Compiled: size of the program, KB

<!-- chart: collections-size unit=" KB" title="collections: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.8; median of 3 runs" -->
![collections: program size](../charts/collections-size.svg)

| | fledge --release | fledge | rust | c++ |
|---|---:|---:|---:|---:|
| counter | 178 | 145 | 🔴 444 | 🟢 **35** |
| deque | 144 | 145 | 🔴 426 | 🟢 **34** |
| heap | 144 | 145 | 🔴 426 | 🟢 **34** |
| lru | 161 | 145 | 🔴 443 | 🟢 **35** |
| set | 144 | 145 | 🔴 426 | 🟢 **34** |
| sorted_map | 162 | 145 | 🔴 442 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: collections-interp-time unit=" s" title="collections: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.8; median of 3 runs" -->
![collections: run time, interpreters](../charts/collections-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| counter | 0.338 | 🟢 **0.0622** | 🔴 1.75 | 0.266 | 0.676 | 0.304 | 0.188 | 0.0793 | 0.663 |
| deque | 0.82 | 🟢 **0.0674** | 🔴 2.53 | 0.643 | – | – | – | – | 1.27 |
| heap | 1.41 | 🟢 **0.159** | 🔴 2.02 | 0.676 | – | – | – | – | – |
| lru | 1.17 | 🟢 **0.124** | 1.38 | 🔴 2.14 | – | – | – | – | 0.598 |
| set | 0.423 | 0.104 | 🔴 1.68 | 0.31 | 0.805 | 0.438 | 0.182 | 🟢 **0.0915** | 0.941 |
| sorted_map | 🔴 0.564 | 🟢 **0.145** | – | – | – | – | – | – | – |

### Interpreters: peak memory, MB

<!-- chart: collections-interp-memory unit=" MB" title="collections: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.8; median of 3 runs" -->
![collections: peak memory, interpreters](../charts/collections-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| counter | 13.0 | 14.9 | 24.1 | 31.0 | 🔴 46.1 | 🔴 46.8 | 8.5 | 🟢 **3.8** | 23.6 |
| deque | 123.7 | 🟢 **72.1** | 🔴 255.9 | 216.1 | – | – | – | – | 🟢 **73.1** |
| heap | 26.5 | 🟢 **13.2** | 🔴 58.2 | 38.9 | – | – | – | – | – |
| lru | 24.0 | 🟢 **13.4** | 🔴 83.6 | 27.8 | – | – | – | – | 23.3 |
| set | 22.5 | 23.6 | 99.5 | 61.1 | 78.5 | 🔴 106.8 | 34.4 | 🟢 **15.8** | 60.0 |
| sorted_map | 🟢 **27.8** | 🔴 29.0 | – | – | – | – | – | – | – |

### Size of the source: lines / tokens

| | fledge | rust | c++ | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| counter | 14 / 94 | 16 / 174 | 19 / 199 | 7 / 74 | 11 / 118 | 9 / 123 | 11 / 158 | 7 / 57 |
| deque | 18 / 112 | 18 / 141 | 13 / 159 | 12 / 90 | 10 / 147 | – | – | 9 / 84 |
| heap | 24 / 138 | 24 / 192 | 23 / 206 | 18 / 103 | 18 / 168 | – | – | – |
| lru | 16 / 109 | 75 / 683 | 28 / 244 | 16 / 90 | 19 / 166 | – | – | 16 / 88 |
| set | 21 / 141 | 21 / 173 | 20 / 176 | 15 / 100 | 17 / 166 | 16 / 140 | 17 / 145 | 17 / 98 |
| sorted_map | 35 / 261 | 33 / 314 | 30 / 330 | – | – | – | – | – |

Where Fledge loses, and why: `deque` and `heap` return `T?` from every pop; a `T?` of a number is now a value
(spec/values.md), a tag and the number in registers, no longer a 16-byte box in the arena (deque was 1.3× Rust with
the box, heap 1.08×; both now tie Rust). `counter` is 1.13× C++, whose `std::hash<int>` is the identity; Fledge
hashes every key with a 64-bit multiply. Memory is higher everywhere because grown arrays and hash tables stay in the
arena until the program ends. Set, Counter and LRU are open-addressing tables in Fledge (`hash(x)`, at most half
full), SortedMap is sorted chunks of 256 keys (as Python's sortedcontainers).

## points (value structs)

Not a module: the benchmark of value structs (spec/values.md), `python3 bench/points/bench.py [runs]`. A million
points `{x, y, z, mass}` (f64) in an array, 50 steps: each point is replaced by a new one made by a function, the
points are summed weighted (functions that take and return Points), then the points near the center are counted.
Point is never changed in place, so Fledge keeps it as a value: the array holds the numbers inline and functions
take and return them in registers. C, C++ and Rust use structs by value. `near += 1` counts in an int, which
Fledge checks for overflow; release builds check once before the loop that the count cannot overflow, and run a
copy of the loop without the check (tests/counters.sh), which clang vectorizes: 0.213 s before, 0.09 s now.

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load about 10 (other agents); best of 5 runs (`bench.py 5 --min`).

### Compiled: run time, seconds

<!-- chart: points-run-time unit=" s" title="points: run time, compiled" caption="Apple M3 Ultra, 2026-12-18, load 10; best of 5 runs" -->
![points: run time, compiled](../charts/points-run-time.svg)

| | fledge --release | fledge | rust | c | c++ |
|---|---:|---:|---:|---:|---:|
| 1000k points x 50 | 0.0899 | 🔴 0.379 | 🟢 **0.0757** | 0.0808 | 0.08 |

### Compiled: peak memory, MB

<!-- chart: points-memory unit=" MB" title="points: peak memory, compiled" caption="Apple M3 Ultra, 2026-12-18" -->
![points: peak memory, compiled](../charts/points-memory.svg)

| | fledge --release | fledge | rust | c | c++ |
|---|---:|---:|---:|---:|---:|
| points | 🔴 34.3 | 🔴 34.3 | 🟢 **31.9** | 🟢 **31.7** | 🟢 **31.7** |

### Interpreters: run time, seconds

100k points, 10 steps.

<!-- chart: points-interp-run-time unit=" s" title="points: run time, interpreters" caption="Apple M3 Ultra, 2026-12-18, load 12; best of 5 runs" -->
![points: run time, interpreters](../charts/points-interp-run-time.svg)

| | fledge interp | fledge run | python | node | bun | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|
| 100k points x 10 | 0.0837 | 🟢 **0.0137** | 🔴 1.4 | 0.114 | 0.0667 | 1.2 | 0.0646 |

### Interpreters: peak memory, MB

<!-- chart: points-interp-memory unit=" MB" title="points: peak memory, interpreters" caption="Apple M3 Ultra, 2026-12-18" -->
![points: peak memory, interpreters](../charts/points-interp-memory.svg)

| | fledge interp | fledge run | python | node | bun | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|
| 100k points x 10 | 99.9 | 🟢 **11.4** | 29.6 | 🔴 141.8 | 67.3 | 53.9 | 63.0 |
