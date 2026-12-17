# Benchmarks of the standard modules

Each module has a folder here with 2–4 typical workloads, written in Fledge, Rust (a Cargo project of its own,
built with `--release`) and C where natural, and in languages that run from source: Python, PHP, JavaScript
(Node.js and Bun), Ruby (YJIT) and Lua (5.4 and LuaJIT), each with its usual library for the task.
`bench.py` in the folder builds and runs them, checks that all print the same, and prints the tables below.
Shared code: `common.py`.

Every module has two kinds of tables. Compiled: `fledge --release`, `fledge` (`fledge build`), Rust and C.
Interpreters: `fledge interp` (`fledge run --interpret`), `fledge run` (the JIT, for reference), Python, PHP
(opcache with its tracing JIT), Node.js, Bun, Ruby, Lua 5.4 and LuaJIT. – means the language has no usual library
for the task (said below each module).

```
python3 bench/run.py --modules          # all modules
python3 bench/run.py --modules c 7      # one module, median of 7 runs
```

Columns: `fledge --release` is `fledge build --release`, `fledge` is `fledge build`, `fledge run` compiles in
memory and runs (its time includes compiling), `fledge interp` runs without making machine code.
🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run benchmarks when `uptime` shows a load below ~16.

## c

Call overhead of a trivial C function. `add`: `s = add(s, i)` with `int64_t add(int64_t, int64_t)`, 300M times.
`text`: a 13-byte text to `int64_t text_len(const char *)`, 50M times. add.c is compiled on its own, so no
version can inline it. Fledge copies a text for C, because C wants a zero byte at its end (on the stack below 64
bytes); C passes its pointer; Rust makes a `CString` per call.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, median of 5 runs; other agents were running (load
15-21). rustc 1.99.1, Apple clang 17.0.0; Python 3.15.2, PHP 8.6.1 (opcache, tracing JIT), Node.js 22.23, Bun 1.4.5,
Ruby 4.0.10 with YJIT, Lua 5.4.9, LuaJIT 2.1.

Run from source, through each language's own FFI: Python ctypes, PHP FFI, bun:ffi, Ruby Fiddle, the LuaJIT FFI;
Node.js and Lua 5.4 have none (–). They make 10M and 5M calls; the time of a run with no calls (start-up,
compiling) is taken off.

### Run time, seconds

<!-- chart: c-run-time unit=" s" title="c: Run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.2" -->
![c: Run time, seconds](../charts/c-run-time.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| add, 300M calls | 0.261 | 0.261 | 0.263 | 0.261 |
| text, 50M calls | 🟢 **0.286** | 0.646 | 🟢 **0.291** | 🔴 1.7 |

### Time per call, nanoseconds (the loop included)

<!-- chart: c-per-call unit=" ns" title="c: Time per call, nanoseconds (the loop included)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.2" -->
![c: Time per call, nanoseconds (the loop included)](../charts/c-per-call.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| add | 0.87 | 0.87 | 0.88 | 0.87 |
| text | 🟢 **5.73** | 12.93 | 🟢 **5.82** | 🔴 33.93 |

### Peak memory, MB

<!-- chart: c-memory unit=" MB" title="c: Peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.2" -->
![c: Peak memory, MB](../charts/c-memory.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| add | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 |
| text | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 🔴 2.2 |

### Interpreters: time per call, nanoseconds (10M and 5M calls, less start-up)

<!-- chart: c-interp-per-call unit=" ns" title="c: Interpreters: time per call, nanoseconds (10M and 5M calls, less start-up)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.2" -->
![c: Interpreters: time per call, nanoseconds (10M and 5M calls, less start-up)](../charts/c-interp-per-call.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby | lua 5.4 | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| add | 28.0 | 1.1 | 341.8 | 56.5 | – | 10.3 | 🔴 707.2 | – | 🟢 **0.9** |
| text | 37.7 | 13.9 | 220.7 | 50.4 | – | 71.3 | 🔴 875.9 | – | 🟢 **5.7** |

### Interpreters: peak memory, MB

<!-- chart: c-interp-memory unit=" MB" title="c: Interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.2" -->
![c: Interpreters: peak memory, MB](../charts/c-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby | lua 5.4 | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| add | 3.9 | 4.7 | 11.3 | 27.4 | – | 🔴 28.4 | 18.7 | – | 🟢 **1.8** |
| text | 3.8 | 4.7 | 11.1 | 26.9 | – | 🔴 46.6 | 19.5 | – | 🟢 **1.7** |

### Size of the program, KB

<!-- chart: c-size unit=" KB" title="c: Size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.2" -->
![c: Size of the program, KB](../charts/c-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| calls | 51 | 126 | 🟢 **33** | 🔴 444 |

### Size of the source: lines / tokens

<!-- chart: c-source unit="" title="c: Size of the source: lines / tokens" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.2" -->
![c: Size of the source: lines / tokens](../charts/c-source.svg)

| | fledge | c | rust |
|---|---:|---:|---:|
| lines | 19 | 🟢 **17** | 🔴 22 |
| tokens | 🟢 **120** | 172 | 🔴 221 |

### Size of the source, run from source: lines / tokens

<!-- chart: c-source-interp unit="" title="c: Size of the source, run from source: lines / tokens" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 15.2" -->
![c: Size of the source, run from source: lines / tokens](../charts/c-source-interp.svg)

| | fledge | python | php | bun | ruby | luajit |
|---|---:|---:|---:|---:|---:|---:|
| lines | 🔴 19 | 🟢 **13** | 15 | 15 | 16 | 16 |
| tokens | 120 | 143 | 163 | 🔴 192 | 🟢 **107** | 141 |

A call from Fledge costs what it costs from C and Rust: about 1 ns, in a loop that waits for each result.
`fledge build` and `fledge run` call a runtime function to copy each text; `fledge --release` copies it inline.

## regex

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, median of 5 runs; other agents were running (load
15-21). rustc 1.99.1, Apple clang 17.0.0; Python 3.15.2, PHP 8.6.1 (opcache, tracing JIT), Node.js 22.23, Bun 1.4.5,
Ruby 4.0.10 with YJIT, Lua 5.4.9, LuaJIT 2.1.
A 100 MB web server log (gen.py). C is PCRE2 with its JIT; Rust the regex crate. ips: count IPv4 addresses with \b;
captures: sum a group over 5xx lines; replace: mask e-mails; ignorecase: count (?i)timeout|refused.

Fledge passes the text to C once per call (a copy with a zero byte), and builds a `regex.Match` for each match;
the engine alone (std/regex.c, called from C) takes captures 0.15, ignorecase 0.08, ips 0.10, replace 0.17 s. Rust and PCRE2 find literals
inside the pattern (`@example.com`) with SIMD, which this engine does only for prefixes. url and html have
no benchmark: they work on short texts.

Run from source: Python re, PHP preg (PCRE2 with its JIT), JavaScript RegExp (Node.js and Bun), Ruby (Onigmo), Lua
patterns. Lua patterns have no `\b`, `{1,3}`, `|` or `(?i)`: ips uses frontiers (`%f[%w_]`), ignorecase lowers the
text and counts both words.

### Run time, seconds

<!-- chart: regex-time unit=" s" title="regex: run time" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.5; median of 5 runs" -->
![regex: run time](../charts/regex-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| captures | 🔴 0.198 | 🔴 0.195 | 0.0533 | 🟢 **0.0361** |
| ignorecase | 🔴 0.119 | 🔴 0.121 | 🟢 **0.0414** | 0.0722 |
| ips | 🔴 0.149 | 🔴 0.152 | 🟢 **0.103** | 0.138 |
| replace | 🔴 0.219 | 🔴 0.22 | 🟢 **0.0869** | 0.152 |

### Peak memory, MB

<!-- chart: regex-memory unit=" MB" title="regex: peak memory" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.5; median of 5 runs" -->
![regex: peak memory](../charts/regex-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| captures | 🔴 226.6 | 🔴 226.6 | 🟢 **99.3** | 🟢 **98.1** |
| ignorecase | 🔴 215.5 | 🔴 215.6 | 🟢 **99.0** | 🟢 **98.0** |
| ips | 🔴 303.4 | 🔴 303.5 | 🟢 **99.5** | 🟢 **98.1** |
| replace | 🔴 414.6 | 🔴 414.5 | 🟢 **189.6** | 🟢 **188.4** |

### Size of the program, KB

<!-- chart: regex-size unit=" KB" title="regex: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.5; median of 5 runs" -->
![regex: program size](../charts/regex-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| captures | 87 | 160 | 🔴 1731 | 🟢 **34** |
| ignorecase | 86 | 160 | 🔴 1730 | 🟢 **34** |
| ips | 86 | 160 | 🔴 1729 | 🟢 **33** |
| replace | 87 | 160 | 🔴 1732 | 🟢 **33** |

### Interpreters: run time from source, seconds (Fledge run, the JIT, for reference)

<!-- chart: regex-interp-time unit=" s" title="regex: run time from source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.5; median of 5 runs" -->
![regex: run time from source](../charts/regex-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby | lua 5.4 | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 0.218 | 0.199 | 0.153 | 0.092 | 0.154 | 🟢 **0.0549** | 0.162 | 🔴 0.795 | 0.578 |
| ignorecase | 0.141 | 0.127 | 🔴 1.52 | 0.118 | 0.169 | 🟢 **0.0507** | 0.399 | 🔴 1.55 | 1.1 |
| ips | 0.224 | 🟢 **0.156** | 1.15 | 0.181 | 0.194 | 0.225 | 0.479 | 🔴 2.07 | 1.57 |
| replace | 0.242 | 0.225 | 2.19 | 🟢 **0.191** | 0.687 | 0.288 | 2.92 | 3.48 | 🔴 3.61 |

### Interpreters: peak memory, MB

<!-- chart: regex-interp-memory unit=" MB" title="regex: peak memory, from source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.5; median of 5 runs" -->
![regex: peak memory, from source](../charts/regex-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby | lua 5.4 | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 229.1 | 233.7 | 205.0 | 143.5 | 🔴 363.7 | 154.8 | 🟢 **129.1** | 227.3 | 258.4 |
| ignorecase | 218.0 | 222.4 | 213.7 | 🟢 **122.7** | 🔴 365.6 | 129.0 | 🟢 **121.1** | 300.8 | 🔴 354.8 |
| ips | 306.1 | 310.6 | 256.4 | 🟢 **122.6** | 🔴 409.0 | 155.1 | 150.6 | 226.2 | 258.4 |
| replace | 417.0 | 421.7 | 340.1 | 223.8 | 445.2 | 220.0 | 🟢 **203.7** | 367.1 | 🔴 553.7 |

### Size of the source: lines / tokens

| | fledge | rust | c |
|---|---:|---:|---:|
| captures | 10 / 99 | 12 / 165 | 35 / 332 |
| ignorecase | 5 / 49 | 7 / 109 | 33 / 290 |
| ips | 5 / 89 | 7 / 140 | 33 / 330 |
| replace | 5 / 58 | 7 / 116 | 30 / 300 |

### Size of the source, run from source: lines / tokens

| | fledge | python | php | js | ruby | lua |
|---|---:|---:|---:|---:|---:|---:|
| captures | 10 / 99 | 7 / 82 | 4 / 75 | 7 / 95 | 3 / 69 | 7 / 87 |
| ignorecase | 5 / 49 | 3 / 49 | 3 / 43 | 2 / 50 | 2 / 32 | 8 / 75 |
| ips | 5 / 89 | 3 / 80 | 3 / 77 | 2 / 85 | 2 / 66 | 6 / 104 |
| replace | 5 / 58 | 3 / 56 | 3 / 56 | 2 / 61 | 2 / 42 | 3 / 59 |


## csv

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-18, median of 5 runs; other agents were running (load
15-21). rustc 1.99.1, Apple clang 17.0.0; Python 3.15.2, PHP 8.6.1 (opcache, tracing JIT), Node.js 22.23, Bun 1.4.5,
Ruby 4.0.10 with YJIT, Lua 5.4.9, LuaJIT 2.1.
A table of 1M rows, 50 MB (gen.py), some fields quoted. Rust: the csv crate (with serde for read). read: into
structs; parse: into rows of texts; write: 1M rows to text; stream: a file row by row.

csv.read into structs needs `csv.read(Row, text)`, which waits for the code that json.read makes
(claude/modules-io); until then it has no Fledge column. stream: Fledge keeps the memory of every row, because
the reader is changed in the loop and the compiler does not free what it may still hold.

Run from source: Python csv, PHP fgetcsv/fputcsv, Ruby's csv gem. JavaScript and Lua have no CSV reader in their
standard libraries (–).

### Run time, seconds

<!-- chart: csv-time unit=" s" title="csv: run time" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.7; median of 5 runs" -->
![csv: run time](../charts/csv-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **0.129** | 0.186 | 🔴 0.274 |
| read | – | – | 0.319 |
| stream | 🟢 **0.137** | 🔴 0.196 | 🔴 0.195 |
| write | 🟢 **0.122** | 🔴 0.232 | 0.142 |

### Peak memory, MB

<!-- chart: csv-memory unit=" MB" title="csv: peak memory" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.7; median of 5 runs" -->
![csv: peak memory](../charts/csv-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🔴 272.7 | 🔴 271.8 | 🟢 **259.7** |
| read | – | – | 268.3 |
| stream | 🔴 326.8 | 🔴 326.9 | 🟢 **2.2** |
| write | 255.2 | 🔴 269.7 | 🟢 **31.0** |

### Size of the program, KB

<!-- chart: csv-size unit=" KB" title="csv: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.7; median of 5 runs" -->
![csv: program size](../charts/csv-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **70** | 143 | 🔴 467 |
| read | – | – | 503 |
| stream | 🟢 **53** | 143 | 🔴 466 |
| write | 🟢 **52** | 144 | 🔴 463 |

### Interpreters: run time from source, seconds (Fledge run, the JIT, for reference)

<!-- chart: csv-interp-time unit=" s" title="csv: run time from source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.7; median of 5 runs" -->
![csv: run time from source](../charts/csv-interp-time.svg)

| | fledge interp | fledge run | python | php | ruby |
|---|---:|---:|---:|---:|---:|
| parse | 1.18 | 🟢 **0.191** | 1.22 | 0.995 | 🔴 6.82 |
| read | – | – | 2.18 | 🟢 **1.14** | 🔴 9.16 |
| stream | 1.22 | 🟢 **0.196** | 0.668 | 0.774 | 🔴 5.28 |
| write | 0.585 | 0.243 | 0.662 | 🟢 **0.23** | 🔴 1.16 |

### Interpreters: peak memory, MB

<!-- chart: csv-interp-memory unit=" MB" title="csv: peak memory, from source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.7; median of 5 runs" -->
![csv: peak memory, from source](../charts/csv-interp-memory.svg)

| | fledge interp | fledge run | python | php | ruby |
|---|---:|---:|---:|---:|---:|
| parse | 🟢 **273.9** | 🟢 **278.1** | 462.7 | 499.5 | 🔴 615.6 |
| read | – | – | 🔴 408.2 | 🟢 **345.3** | 🔴 405.6 |
| stream | 🔴 329.5 | 🔴 333.3 | 🟢 **11.4** | 26.8 | 20.9 |
| write | 🔴 272.6 | 🔴 276.4 | 75.7 | 78.2 | 🟢 **48.1** |

### Size of the source: lines / tokens

| | fledge | rust |
|---|---:|---:|
| parse | 5 / 66 | 8 / 169 |
| read | – | 21 / 252 |
| stream | 16 / 98 | 11 / 135 |
| write | 10 / 151 | 13 / 216 |

### Size of the source, run from source: lines / tokens

| | fledge | python | php | ruby |
|---|---:|---:|---:|---:|
| parse | 5 / 66 | 4 / 65 | 7 / 114 | 3 / 56 |
| read | – | 15 / 177 | 23 / 294 | 7 / 168 |
| stream | 16 / 98 | 9 / 71 | 10 / 120 | 7 / 58 |
| write | 10 / 151 | 9 / 163 | 9 / 215 | 8 / 147 |
