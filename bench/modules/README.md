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

**Baseline for 1.0:** every table below was measured again on 18 December 2026 in one pass, after all feature
branches were merged (integration commit 3a139f9), one module after the other: Apple M3 Ultra, macOS 15.6, best of 5
interleaved runs (`bench.py 5 --min`; http: best of 5 wrk runs; jobs, llm, mail, websocket: median of 5, their runner
has no `--min`). Other software and agents were running: load 9-12 (c to config, jobs to process), 13-17 (csv to
http, json, regex to vector, websocket), 18-31 (zip, image, audio, window); each chart caption has the load of its
module. Python 3.15.2, Ruby 4.0.10 (arm64), Node.js 22.23, Bun 1.4.5, PHP 8.6.1, Lua 5.5.1, LuaJIT 2.1; image, audio and
window use Python 3.10 for Pillow and numpy. Source tokens were not counted again (gpt-tokenizer not installed); the
source did not change. The dates and loads in the text of each section may be older than its tables.

**More compiled languages:** json, regex, collections, sqlite and http also have C# (JIT and NativeAOT), Java, Kotlin,
Go, Swift and Zig, built by [bench/langs.py](../langs.py) and measured later on 18 December 2026, all columns of a
module again in one interleaved run (http: best of 3). Exceptions: regex was measured again, all columns in one run, on
21 December 2026; program sizes of Fledge, Rust, C and C++ in
regex, collections, sqlite and json are from later builds, with dead code stripped from Fledge programs. Java, Kotlin and C# sizes are the .jar or .dll only: they need
an installed JVM (about 300 MB) or .NET runtime (about 70 MB), so a green mark there is not a smaller installation.

## c

Call overhead of a trivial C function. `add`: `s = add(s, i)` with `int64_t add(int64_t, int64_t)`, 300M times.
`text`: a 13-byte text to `int64_t text_len(const char *)`, 50M times. add.c is compiled on its own, so no
version can inline it. Fledge copies a text for C, because C wants a zero byte at its end (on the stack below 64
bytes); C passes its pointer; Rust makes a `CString` per call.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-21, median of 9 runs; other agents were running (load 11).
rustc 1.99.1, Apple clang 17.0.0; Python 3.15.2, PHP 8.6.1, Node.js 22.23, Bun 1.4.5, Ruby 4.0.10, Lua 5.5.1,
LuaJIT 2.1.

Run from source, through each language's own FFI: Python ctypes, PHP FFI, bun:ffi, Ruby Fiddle, the LuaJIT FFI;
Node.js and Lua have none (–). They make 10M and 5M calls; the time of a run with no calls (start-up, compiling) is
taken off.

### c, compiled: run time, seconds

<!-- chart: c-run-time unit=" s" title="c, compiled: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 11.3" -->
![c, compiled: run time, seconds](../charts/c-run-time.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| add, 300M calls | 0.25 | 0.251 | 0.249 | 0.249 |
| text, 50M calls | 0.29 | 0.402 | 🟢 **0.277** | 🔴 1.59 |

### c, compiled: time per call, nanoseconds (the loop included)

<!-- chart: c-per-call unit=" ns" title="c, compiled: time per call, nanoseconds (the loop included)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 11.3" -->
![c, compiled: time per call, nanoseconds (the loop included)](../charts/c-per-call.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| add | 0.83 | 0.84 | 0.83 | 0.83 |
| text | 5.81 | 8.04 | 🟢 **5.54** | 🔴 31.82 |

### c, compiled: peak memory, MB

<!-- chart: c-memory unit=" MB" title="c, compiled: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 11.3" -->
![c, compiled: peak memory, MB](../charts/c-memory.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| add | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 |
| text | 🟢 **1.2** | 🟢 **1.2** | 🟢 **1.2** | 🔴 2.2 |

### c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up)

<!-- chart: c-interp-per-call unit=" ns" title="c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 11.3" -->
![c, interpreters: time per call, nanoseconds (10M and 5M calls, less start-up)](../charts/c-interp-per-call.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| add | 21.0 | 1.1 | 241.0 | 57.9 | – | 9.3 | – | 🟢 **0.6** | 🔴 785.5 |
| text | 31.1 | 8.8 | 181.0 | 52.7 | – | 68.6 | – | 🟢 **5.4** | 🔴 962.3 |

### c, interpreters: peak memory, MB

<!-- chart: c-interp-memory unit=" MB" title="c, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 11.3" -->
![c, interpreters: peak memory, MB](../charts/c-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| add | 6.5 | 8.5 | 9.4 | 22.9 | – | 🔴 28.3 | – | 🟢 **1.7** | 15.9 |
| text | 6.5 | 8.5 | 9.3 | 22.9 | – | 🔴 46.5 | – | 🟢 **1.7** | 18.0 |

### c, compiled: size of the program, KB

<!-- chart: c-size unit=" KB" title="c, compiled: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 11.3; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![c, compiled: size of the program, KB](../charts/c-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| calls | 35 | 55 | 🟢 **33** | 🔴 444 |

### c, compiled: size of the source, lines / tokens

<!-- chart: c-source unit="" title="c, compiled: size of the source, lines / tokens" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 11.3" -->
![c, compiled: size of the source, lines / tokens](../charts/c-source.svg)

| | fledge | c | rust |
|---|---:|---:|---:|
| lines | 🟢 **12** | 17 | 🔴 22 |
| tokens | 🟢 **108** | 172 | 🔴 221 |

### c, interpreters: size of the source, lines / tokens

<!-- chart: c-source-interp unit="" title="c, interpreters: size of the source, lines / tokens" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 11.3" -->
![c, interpreters: size of the source, lines / tokens](../charts/c-source-interp.svg)

| | fledge | python | php | bun | ruby | luajit |
|---|---:|---:|---:|---:|---:|---:|
| lines | 🟢 **12** | 13 | 15 | 15 | 🔴 16 | 🔴 16 |
| tokens | 🟢 **108** | 143 | 163 | 🔴 192 | 🟢 **107** | 141 |

A call from Fledge costs what it costs from C and Rust: about 1 ns, in a loop that waits for each result.
`fledge build` and `fledge run` call a runtime function to copy each text; `fledge --release` copies it inline.

## regex

Fledge passes the text to C in place and builds a `regex.Match` for each match. captures takes the matches one
by one with `regex.scan`, as Rust's `captures_iter` and Python's `finditer` do (with `find_all` all matches at once:
132 MB); replace writes the new text once in C, into room of the old length while `to` is no longer than the
shortest match (before 21 December 2026: in pieces joined at the end, 318 MB). ASM: the engine's prefilters
use hand-written vector code (src/runtime.c "simd"; NEON here, SSE2/AVX2 on x86-64): a literal prefix
(`status=5`) is found with a vector memmem, and a pattern whose first bytes are a small set (`(?i)timeout|refused`)
skips to places where the first three bytes are in the sets of their places (shufti on three bytes).
`fledge --release no-asm` is the same program with `FLEDGE_NO_ASM=1`: captures 0.126 -> 0.055 s, ignorecase
0.104 -> 0.042 s. Like Rust and PCRE2, the engine finds a literal inside the pattern (`@example.com`) first and
takes groups of short matches with a bounded backtracker (before December 2026: a Pike VM, captures 0.112 s and
replace 0.216 s). url and html have no benchmark: they work on short texts.

Apple M3 Ultra, macOS 15.6 (Darwin 24.6.0), 2026-12-21, best of 5 runs (`--min`), all columns in one run; other agents
were running (load 7). rustc 1.99.1, Apple clang 17.0.0; Python 3.15.2, PHP 8.6.1, Node.js 22.23, Bun 1.4.5, Ruby 4.0.10, Lua 5.5.1,
LuaJIT 2.1.

A 100 MB web server log (gen.py). C is PCRE2 with its JIT; Rust the regex crate. ips: count IPv4 addresses with \b;
captures: sum a group over 5xx lines; replace: mask e-mails; ignorecase: count (?i)timeout|refused. Run from
source: Python re, PHP preg (PCRE2 with its JIT), JavaScript RegExp (Node.js and Bun), Ruby (Onigmo), Lua patterns.
Lua patterns have no `\b`, `{1,3}`, `|` or `(?i)`: ips uses frontiers (`%f[%w_]`), ignorecase lowers the text and
counts both words.

Other compiled languages: C# System.Text.RegularExpressions with
[GeneratedRegex] (source-generated, also under NativeAOT); Java java.util.regex; Kotlin kotlin.text.Regex
(java.util.regex underneath); Go regexp (RE2); Swift Regex (the language's own, Swift 5.7+; ips with
.wordBoundaryKind(.simple), the \b of the other engines; NSRegularExpression not used). Zig has no regex in its
standard library and is left out. Times are whole processes, so JVM and .NET start-up and JIT warm-up count.

### Compiled: run time, seconds

<!-- chart: regex-time unit=" s" title="regex: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.9; best of 5 runs" -->
![regex: run time, compiled](../charts/regex-time.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 0.0472 | 0.113 | 0.0495 | 0.0492 | 🟢 **0.0342** | 0.201 | 0.158 | 0.195 | 0.273 | 0.176 | 🔴 2.36 |
| ignorecase | 🟢 **0.0321** | 0.0951 | 🟢 **0.0319** | 0.038 | 0.0656 | 0.144 | 0.101 | 0.708 | 0.866 | 3.11 | 🔴 19.5 |
| ips | 🟢 **0.095** | 0.119 | 🟢 **0.0957** | 0.0987 | 0.133 | 0.593 | 0.396 | 0.747 | 0.831 | 2.51 | 🔴 22.2 |
| replace | 🟢 **0.0587** | 0.11 | 🟢 **0.0583** | 0.0815 | 0.148 | 0.207 | 0.143 | 0.979 | 1.04 | 2.64 | 🔴 14.3 |

### Compiled: peak memory, MB

<!-- chart: regex-memory unit=" MB" title="regex: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.9; best of 5 runs" -->
![regex: peak memory, compiled](../charts/regex-memory.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 🟢 **98.0** | 🟢 **97.9** | 🟢 **97.9** | 🟢 **99.1** | 🟢 **98.0** | 446.0 | 412.7 | 301.2 | 🔴 486.5 | 129.8 | 260.6 |
| ignorecase | 🟢 **97.9** | 🟢 **97.9** | 🟢 **97.9** | 🟢 **99.0** | 🟢 **98.0** | 🔴 426.4 | 395.2 | 254.8 | 🔴 438.9 | 123.5 | 241.1 |
| ips | 🟢 **97.9** | 🟢 **97.9** | 🟢 **97.9** | 🟢 **99.5** | 🟢 **98.0** | 427.6 | 395.0 | 353.0 | 🔴 524.1 | 211.5 | 405.7 |
| replace | 🟢 **188.2** | 🟢 **188.2** | 🟢 **188.2** | 🟢 **189.6** | 🟢 **188.3** | 621.6 | 589.8 | 581.9 | 🔴 697.2 | 382.0 | 260.4 |

### Compiled: size of the program, KB

<!-- chart: regex-size unit=" KB" title="regex: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.9; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![regex: program size](../charts/regex-size.svg)

| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 119 | 127 | 1731 | 34 | 8 | 1515 | 🟢 **1** | 🔴 5743 | 2786 | 56 |
| ignorecase | 103 | 127 | 1730 | 34 | 8 | 1499 | 🟢 **1** | 🔴 5742 | 2769 | 53 |
| ips | 103 | 127 | 1729 | 33 | 8 | 1369 | 🟢 **1** | 🔴 5742 | 2769 | 53 |
| replace | 152 | 127 | 1732 | 33 | 8 | 1742 | 🟢 **1** | 🔴 5742 | 2769 | 53 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: regex-interp-time unit=" s" title="regex: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.9; best of 5 runs" -->
![regex: run time, interpreters](../charts/regex-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 0.0788 | 0.0581 | 0.145 | 0.0832 | 0.14 | 🟢 **0.0531** | 🔴 0.791 | 0.551 | 0.156 |
| ignorecase | 🟢 **0.0356** | 0.0381 | 🔴 1.48 | 0.108 | 0.15 | 0.0458 | 1.23 | 1.05 | 0.387 |
| ips | 🟢 **0.1** | 🟢 **0.102** | 1.11 | 0.177 | 0.181 | 0.221 | 🔴 1.88 | 1.51 | 0.466 |
| replace | 🟢 **0.0631** | 🟢 **0.0639** | 2.09 | 0.18 | 0.648 | 0.271 | 🔴 3.33 | 🔴 3.28 | 2.8 |

### Interpreters: peak memory, MB

<!-- chart: regex-interp-memory unit=" MB" title="regex: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.9; best of 5 runs" -->
![regex: peak memory, interpreters](../charts/regex-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 🟢 **104.2** | 112.6 | 204.7 | 139.6 | 🔴 362.5 | 154.8 | 🟢 **104.8** | 258.4 | 127.3 |
| ignorecase | 🟢 **104.2** | 112.5 | 213.2 | 118.7 | 🔴 364.7 | 128.4 | 201.0 | 🔴 354.8 | 118.6 |
| ips | 🟢 **104.1** | 112.4 | 255.8 | 118.8 | 🔴 407.5 | 155.1 | 108.2 | 258.4 | 148.2 |
| replace | 🟢 **194.4** | 203.0 | 338.9 | 211.4 | 443.9 | 219.8 | 🟢 **198.2** | 🔴 537.1 | 201.6 |

### Size of the source: lines / tokens

| | fledge | rust | c | C# | Java | Kotlin | Go | Swift | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| captures | 9 / 91 | 12 / 165 | 35 / 332 | 14 / 131 | 16 / 164 | 11 / 109 | 22 / 150 | 9 / 88 | 7 / 82 | 4 / 75 | 7 / 95 | 7 / 87 | 3 / 69 |
| ignorecase | 3 / 40 | 7 / 109 | 33 / 290 | 8 / 75 | 9 / 104 | 5 / 62 | 15 / 97 | 3 / 52 | 3 / 49 | 3 / 43 | 2 / 50 | 8 / 75 | 2 / 32 |
| ips | 3 / 80 | 7 / 140 | 33 / 330 | 8 / 107 | 10 / 149 | 5 / 97 | 15 / 128 | 4 / 93 | 3 / 80 | 3 / 77 | 2 / 85 | 6 / 104 | 2 / 66 |
| replace | 3 / 52 | 7 / 116 | 30 / 300 | 8 / 85 | 9 / 112 | 5 / 71 | 15 / 106 | 3 / 61 | 3 / 56 | 3 / 56 | 2 / 61 | 3 / 59 | 2 / 42 |

Run from
source: Python re, PHP preg (PCRE2 with its JIT), JavaScript RegExp (Node.js and Bun), Ruby (Onigmo), Lua patterns.
Lua patterns have no `\b`, `{1,3}`, `|` or `(?i)`: ips uses frontiers (`%f[%w_]`), ignorecase lowers the text and
counts both words.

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

<!-- chart: csv-time unit=" s" title="csv: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs" -->
![csv: run time, compiled](../charts/csv-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **0.158** | 🔴 0.252 | 🔴 0.251 |
| read | – | – | 0.309 |
| stream | 🟢 **0.177** | 🔴 0.259 | 🟢 **0.177** |
| write | 🟢 **0.124** | 🔴 0.285 | 0.139 |

### Compiled: peak memory, MB

<!-- chart: csv-memory unit=" MB" title="csv: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs" -->
![csv: peak memory, compiled](../charts/csv-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **251.4** | 🟢 **250.5** | 🔴 259.6 |
| read | – | – | 240.4 |
| stream | 🔴 307.5 | 🔴 307.5 | 🟢 **1.7** |
| write | 158.8 | 🔴 172.4 | 🟢 **31.0** |

### Compiled: size of the program, KB

<!-- chart: csv-size unit=" KB" title="csv: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![csv: program size](../charts/csv-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 104 | 🟢 **91** | 🔴 467 |
| read | – | – | 503 |
| stream | 103 | 🟢 **92** | 🔴 466 |
| write | 🟢 **53** | 90 | 🔴 463 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: csv-interp-time unit=" s" title="csv: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs" -->
![csv: run time, interpreters](../charts/csv-interp-time.svg)

| | fledge interp | fledge run | python | php | ruby |
|---|---:|---:|---:|---:|---:|
| parse | 0.599 | 🟢 **0.269** | 1.11 | 0.948 | 🔴 8.06 |
| read | – | – | 2.1 | 🟢 **1.16** | 🔴 12.1 |
| stream | 0.68 | 🟢 **0.283** | 0.614 | 0.763 | 🔴 7.7 |
| write | 0.494 | 0.335 | 0.671 | 🟢 **0.259** | 🔴 1.88 |

### Interpreters: peak memory, MB

<!-- chart: csv-interp-memory unit=" MB" title="csv: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.5; best of 5 runs" -->
![csv: peak memory, interpreters](../charts/csv-interp-memory.svg)

| | fledge interp | fledge run | python | php | ruby |
|---|---:|---:|---:|---:|---:|
| parse | 275.5 | 🟢 **259.7** | 462.2 | 494.0 | 🔴 607.4 |
| read | – | – | 🔴 408.1 | 🟢 **340.9** | 🔴 401.8 |
| stream | 🔴 330.8 | 317.5 | 🟢 **10.9** | 22.0 | 17.5 |
| write | 🔴 274.2 | 182.2 | 75.6 | 70.4 | 🟢 **45.7** |

### Size of the source: lines / tokens

| | fledge | rust | python | php | ruby |
|---|---:|---:|---:|---:|---:|
| parse | 3 / 57 | 8 / 169 | 4 / 65 | 7 / 114 | 3 / 56 |
| read | – | 21 / 252 | 15 / 177 | 23 / 294 | 7 / 168 |
| stream | 11 / 97 | 11 / 135 | 9 / 71 | 10 / 120 | 7 / 58 |
| write | 8 / 146 | 13 / 216 | 9 / 163 | 9 / 215 | 8 / 147 |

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

Apple M3 Ultra, macOS 15.6, 2026-12-18, load about 11 (other agents). Servers: 1 thread(s) where they have threads; load from 4 wrk processes at once, 2 threads each, 64 connections in all, 5 s per run, best of 3. Downloads: 10 x 64 MB from a local Node server, best of 3.
Two things to know when reading it: Zig leads on requests per second with a thread per connection, at about twice
the CPU per request of Fledge, so it is not a one-thread result. And the hello p99 of `fledge` (159.5 ms), Java (756)
and Kotlin (1070) comes from the one run with the most requests per second, not from the best p99; `fledge --release`,
the same server engine, has 0.85 ms, so that of `fledge` is probably a stall of that run; for the JVM it may be warm-up.
They are printed as measured.

### Server, compiled: requests per second

<!-- chart: http-compiled-rps unit="/s" higher title="http server (compiled): requests per second" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http server (compiled): requests per second](../charts/http-compiled-rps.svg)

<!-- higher is better -->
| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello | 131,364 | 131,157 | 119,930 | 131,427 | 101,433 | 117,610 | 🔴 62,948 | 🔴 62,986 | 90,792 | 🟢 **140,097** |
| JSON, 10 items | 120,874 | 116,850 | 84,527 | 105,691 | 64,006 | 97,018 | 🔴 55,662 | 🔴 55,768 | 70,514 | 🟢 **134,846** |
| hello, TLS | 104,012 | 103,461 | n/a | 104,374 | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, compiled: CPU time of the server per request, us

<!-- chart: http-compiled-cpu unit=" us" title="http server (compiled): CPU per request" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http server (compiled): CPU per request](../charts/http-compiled-cpu.svg)

| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello | 🟢 **7.7** | 🟢 **7.7** | 8.5 | 🟢 **7.7** | 18.4 | 16.5 | 🔴 30.8 | 🔴 31.3 | 11.3 | 15.0 |
| JSON, 10 items | 🟢 **8.4** | 8.7 | 12.1 | 9.6 | 28.3 | 19.3 | 🔴 31.7 | 🔴 31.6 | 14.5 | 18.3 |
| hello, TLS | 9.8 | 9.8 | n/a | 9.8 | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, compiled: latency under load, ms

<!-- chart: http-compiled-latency unit=" ms" title="http server (compiled): latency" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http server (compiled): latency](../charts/http-compiled-latency.svg)

| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello p50 | 0.49 | 0.49 | 0.55 | 0.49 | 0.64 | 0.54 | 🔴 0.96 | 🔴 0.95 | 0.70 | 🟢 **0.45** |
| hello p99 | 0.85 | 159.50 | 0.67 | 0.88 | 0.88 | 0.71 | 755.90 | 🔴 1070.00 | 1.21 | 🟢 **0.62** |
| JSON p50 | 0.54 | 0.55 | 0.78 | 0.61 | 1.03 | 0.67 | 🔴 1.15 | 🔴 1.15 | 0.90 | 🟢 **0.46** |
| JSON p99 | 0.98 | 1.01 | 0.88 | 1.13 | 1.74 | 0.98 | 🔴 1.83 | 🔴 1.85 | 1.56 | 🟢 **0.65** |
| TLS p50 | 0.62 | 0.61 | n/a | 0.61 | n/a | n/a | n/a | n/a | n/a | n/a |
| TLS p99 | 1.24 | 1.24 | n/a | 1.21 | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, compiled: memory after the load, MB

<!-- chart: http-compiled-memory unit=" MB" title="http server (compiled): memory" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http server (compiled): memory](../charts/http-compiled-memory.svg)

| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| memory, MB | 🟢 **4.1** | 4.4 | 15.2 | 4.8 | 95.2 | 25.8 | 553.6 | 🔴 573.5 | 13.7 | 19.0 |
| memory with TLS, MB | 11.5 | 11.7 | n/a | 11.8 | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, compiled: size

<!-- chart: http-compiled-size unit="" title="http server (compiled): size" caption="Apple M3 Ultra, 2026-12-18, load 11; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![http server (compiled): size](../charts/http-compiled-size.svg)

| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| binary, KB | 137 | 165 | 1067 | 200 | 20 | 🔴 9084 | 🟢 **3** | 5746 | 🔴 9076 | 575 |
| source: lines / tokens | 31 / 287 | 31 / 287 | 27 / 405 | 57 / 766 | 18 / 247 | 18 / 247 | 44 / 439 | 26 / 309 | 35 / 321 | 49 / 776 |

### Server, interpreters: requests per second

<!-- chart: http-interpreters-rps unit="/s" higher title="http server (interpreters): requests per second" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http server (interpreters): requests per second](../charts/http-interpreters-rps.svg)

<!-- higher is better -->
| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello | 129,855 | n/a | 77,532 | 78,617 | 118,080 | 🟢 **134,219** | 🔴 40,423 | n/a | n/a |
| JSON, 10 items | 🟢 **115,804** | n/a | 40,667 | 65,679 | 96,520 | 101,933 | 🔴 22,032 | n/a | n/a |
| hello, TLS | 104,128 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, interpreters: CPU time of the server per request, us

<!-- chart: http-interpreters-cpu unit=" us" title="http server (interpreters): CPU per request" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http server (interpreters): CPU per request](../charts/http-interpreters-cpu.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello | 🟢 **7.7** | n/a | 13.1 | 13.2 | 8.8 | 🟢 **7.6** | 🔴 30.4 | n/a | n/a |
| JSON, 10 items | 🟢 **8.8** | n/a | 25.1 | 15.7 | 10.8 | 10.0 | 🔴 49.4 | n/a | n/a |
| hello, TLS | 9.8 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, interpreters: latency under load, ms

<!-- chart: http-interpreters-latency unit=" ms" title="http server (interpreters): latency" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http server (interpreters): latency](../charts/http-interpreters-latency.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello p50 | 0.50 | n/a | 0.83 | 0.83 | 0.54 | 🟢 **0.48** | 🔴 1.51 | n/a | n/a |
| hello p99 | 🟢 **0.85** | n/a | 0.92 | 1.70 | 0.98 | 1.01 | 🔴 2.14 | n/a | n/a |
| JSON p50 | 🟢 **0.55** | n/a | 1.55 | 0.98 | 0.66 | 0.63 | 🔴 2.89 | n/a | n/a |
| JSON p99 | 🟢 **1.00** | n/a | 1.77 | 1.95 | 1.12 | 1.30 | 🔴 3.72 | n/a | n/a |
| TLS p50 | 0.62 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |
| TLS p99 | 1.23 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, interpreters: memory after the load, MB

<!-- chart: http-interpreters-memory unit=" MB" title="http server (interpreters): memory" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http server (interpreters): memory](../charts/http-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| memory, MB | 🟢 **13.1** | n/a | 20.4 | 🔴 149.5 | 52.1 | 23.1 | 22.5 | n/a | n/a |
| memory with TLS, MB | 20.0 | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |

### Server, interpreters: size

<!-- chart: http-interpreters-size unit="" title="http server (interpreters): size" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http server (interpreters): size](../charts/http-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 31 / 287 | n/a | 23 / 352 | 20 / 310 | 13 / 160 | 49 / 635 | 26 / 282 | n/a | n/a |

### Client, compiled: download throughput, MB/s

<!-- chart: http-compiled-download unit=" MB/s" higher title="http client (compiled): download" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http client (compiled): download](../charts/http-compiled-download.svg)

<!-- higher is better -->
| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 x 64 MB | 3,881 | 4,013 | 2,779 | 3,916 | 3,255 | 🟢 **4,662** | 977 | 🔴 921 | 🟢 **4,636** | 3,923 | 2,648 |

<!-- chart: http-compiled-download-memory unit=" MB" title="http client (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http client (compiled): peak memory](../charts/http-compiled-download-memory.svg)

| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| peak memory, MB | 138 | 138 | 187 | 🟢 **5** | 154 | 424 | 🔴 796 | 🔴 807 | 196 | 275 | 106 |

### Client, interpreters: download throughput, MB/s

<!-- chart: http-interpreters-download unit=" MB/s" higher title="http client (interpreters): download" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http client (interpreters): download](../charts/http-interpreters-download.svg)

<!-- higher is better -->
| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 x 64 MB | 3,814 | 3,962 | 3,212 | 1,501 | 🟢 **5,508** | 2,637 | 🔴 973 | n/a | n/a |

<!-- chart: http-interpreters-download-memory unit=" MB" title="http client (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-18, load 11" -->
![http client (interpreters): peak memory](../charts/http-interpreters-download-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| peak memory, MB | 148 | 141 | 176 | 🔴 631 | 217 | 🟢 **90** | 239 | n/a | n/a |

## jobs

N tasks, due after 0 to 99 ms, on one scheduler; then wait for all. Rust: tokio timers on one thread. Python:
asyncio `call_later`. Node and Bun: `setTimeout`.

Apple M3 Ultra, macOS 15.6, 2026-12-21, load about 18 (other agents); median of 5 runs. PHP, Ruby, Lua and LuaJIT have no timer scheduler in their standard libraries; the interpreter of Fledge cannot give functions to C yet. The floor is 0.1 s, when the last tasks are due.

### Compiled: run time, seconds

<!-- chart: jobs-compiled-time unit=" s" title="jobs (compiled): run time" caption="Apple M3 Ultra, 2026-12-21, load 18" -->
![jobs (compiled): run time](../charts/jobs-compiled-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| 100,000 tasks | 🟢 **0.119** | 🟢 **0.119** | 🔴 0.177 |
| 1,000,000 tasks | 🟢 **0.320** | 🟢 **0.328** | 🔴 0.783 |

### Compiled: peak memory, MB

<!-- chart: jobs-compiled-memory unit=" MB" title="jobs (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-21, load 18" -->
![jobs (compiled): peak memory](../charts/jobs-compiled-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| 100,000 tasks | 🟢 **17.1** | 🟢 **16.9** | 🔴 33.9 |
| 1,000,000 tasks | 125.0 | 🟢 **119.8** | 🔴 341.7 |

### Compiled: size

<!-- chart: jobs-compiled-size unit="" title="jobs (compiled): size" caption="Apple M3 Ultra, 2026-12-21, load 18" -->
![jobs (compiled): size](../charts/jobs-compiled-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| binary, KB | 🟢 **68** | 129 | 🔴 479 |
| source: lines / tokens | 11 / 61 | 11 / 61 | 15 / 167 |

### Interpreters: run time, seconds

<!-- chart: jobs-interpreters-time unit=" s" title="jobs (interpreters): run time" caption="Apple M3 Ultra, 2026-12-21, load 18" -->
![jobs (interpreters): run time](../charts/jobs-interpreters-time.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 100,000 tasks | 🟢 **0.121** | n/a | 🔴 0.350 | 0.172 | 🟢 **0.120** | n/a | n/a | n/a | n/a |
| 1,000,000 tasks | 🟢 **0.328** | n/a | 🔴 4.041 | 0.352 | 0.692 | n/a | n/a | n/a | n/a |

### Interpreters: peak memory, MB

<!-- chart: jobs-interpreters-memory unit=" MB" title="jobs (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-21, load 18" -->
![jobs (interpreters): peak memory](../charts/jobs-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 100,000 tasks | 🟢 **24.6** | n/a | 37.4 | 🔴 70.7 | 48.2 | n/a | n/a | n/a | n/a |
| 1,000,000 tasks | 🟢 **132.4** | n/a | 240.4 | 🔴 277.4 | 237.3 | n/a | n/a | n/a | n/a |

### Interpreters: size

<!-- chart: jobs-interpreters-size unit="" title="jobs (interpreters): size" caption="Apple M3 Ultra, 2026-12-21, load 18" -->
![jobs (interpreters): size](../charts/jobs-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 11 / 61 | n/a | 13 / 101 | 3 / 64 | 3 / 64 | n/a | n/a | n/a | n/a |

## websocket

Round trips to an echo server in the same program: send a text message, wait for the echo. Rust: tungstenite with a
thread per connection, as Fledge. Bun: `Bun.serve` and `WebSocket`.

Apple M3 Ultra, macOS 15.6, 2026-12-21, load about 13 (other agents); median of 5 runs. Only Bun of the interpreters has a websocket server in its standard library; the interpreter of Fledge cannot give functions to C yet.

### Compiled: run time, seconds

<!-- chart: websocket-compiled-time unit=" s" title="websocket (compiled): run time" caption="Apple M3 Ultra, 2026-12-21, load 13" -->
![websocket (compiled): run time](../charts/websocket-compiled-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| 20,000 round trips of 100 B | 🟢 **0.383** | 🔴 0.400 | 🟢 **0.385** |
| 2,000 round trips of 100 KB | 🟢 **0.138** | 🟢 **0.139** | 🔴 0.144 |

### Compiled: peak memory, MB

<!-- chart: websocket-compiled-memory unit=" MB" title="websocket (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-21, load 13" -->
![websocket (compiled): peak memory](../charts/websocket-compiled-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| 20,000 round trips of 100 B | 🟢 **2.1** | 2.2 | 🔴 2.7 |
| 2,000 round trips of 100 KB | 5.5 | 🔴 5.7 | 🟢 **5.3** |

### Compiled: size

<!-- chart: websocket-compiled-size unit="" title="websocket (compiled): size" caption="Apple M3 Ultra, 2026-12-21, load 13" -->
![websocket (compiled): size](../charts/websocket-compiled-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| binary, KB | 🟢 **121** | 167 | 🔴 619 |
| source: lines / tokens | 19 / 182 | 19 / 182 | 35 / 385 |

### Interpreters: run time, seconds

<!-- chart: websocket-interpreters-time unit=" s" title="websocket (interpreters): run time" caption="Apple M3 Ultra, 2026-12-21, load 13" -->
![websocket (interpreters): run time](../charts/websocket-interpreters-time.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 20,000 round trips of 100 B | 🟢 **0.363** | n/a | n/a | n/a | 🔴 0.391 | n/a | n/a | n/a | n/a |
| 2,000 round trips of 100 KB | 🟢 **0.153** | n/a | n/a | n/a | 🔴 0.188 | n/a | n/a | n/a | n/a |

### Interpreters: peak memory, MB

<!-- chart: websocket-interpreters-memory unit=" MB" title="websocket (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-21, load 13" -->
![websocket (interpreters): peak memory](../charts/websocket-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 20,000 round trips of 100 B | 🟢 **15.0** | n/a | n/a | n/a | 🔴 38.4 | n/a | n/a | n/a | n/a |
| 2,000 round trips of 100 KB | 🟢 **18.8** | n/a | n/a | n/a | 🔴 53.7 | n/a | n/a | n/a | n/a |

### Interpreters: size

<!-- chart: websocket-interpreters-size unit="" title="websocket (interpreters): size" caption="Apple M3 Ultra, 2026-12-21, load 13" -->
![websocket (interpreters): size](../charts/websocket-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 19 / 182 | n/a | n/a | n/a | 11 / 218 | n/a | n/a | n/a | n/a |

## mail

N messages to a local SMTP server (bench/modules/mail/sink.mjs, Node), over one connection as each library does
it: Fledge and C with libcurl (a kept handle), Rust with lettre (pooled), Python smtplib, Ruby Net::SMTP.

Apple M3 Ultra, macOS 15.6, 2026-12-21, load about 8 (other agents); median of 5 runs. Node, Bun, PHP, Lua and LuaJIT have no SMTP client in their standard libraries.

### Compiled: run time, seconds

<!-- chart: mail-compiled-time unit=" s" title="mail (compiled): run time" caption="Apple M3 Ultra, 2026-12-21, load 8" -->
![mail (compiled): run time](../charts/mail-compiled-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 200 messages | 🔴 0.032 | 0.029 | 0.028 | 🟢 **0.025** |
| 2,000 messages | 🟢 **0.163** | 0.171 | 🔴 0.217 | 0.205 |

### Compiled: peak memory, MB

<!-- chart: mail-compiled-memory unit=" MB" title="mail (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-21, load 8" -->
![mail (compiled): peak memory](../charts/mail-compiled-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 200 messages | 🔴 5.3 | 🔴 5.3 | 🟢 **2.0** | 4.7 |
| 2,000 messages | 🔴 5.6 | 🔴 5.7 | 🟢 **2.1** | 4.8 |

### Compiled: size

<!-- chart: mail-compiled-size unit="" title="mail (compiled): size" caption="Apple M3 Ultra, 2026-12-21, load 8; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![mail (compiled): size](../charts/mail-compiled-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| binary, KB | 103 | 108 | 🔴 779 | 🟢 **33** |
| source: lines / tokens | 8 / 117 | 8 / 117 | 17 / 238 | 33 / 394 |

### Interpreters: run time, seconds

<!-- chart: mail-interpreters-time unit=" s" title="mail (interpreters): run time" caption="Apple M3 Ultra, 2026-12-21, load 8" -->
![mail (interpreters): run time](../charts/mail-interpreters-time.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 200 messages | 0.038 | 🟢 **0.036** | 🔴 0.175 | n/a | n/a | n/a | 0.097 | n/a | n/a |
| 2,000 messages | 🟢 **0.166** | 0.238 | 🔴 1.291 | n/a | n/a | n/a | 0.361 | n/a | n/a |

### Interpreters: peak memory, MB

<!-- chart: mail-interpreters-memory unit=" MB" title="mail (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-21, load 8" -->
![mail (interpreters): peak memory](../charts/mail-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 200 messages | 19.9 | 🟢 **14.1** | 25.2 | n/a | n/a | n/a | 🔴 29.6 | n/a | n/a |
| 2,000 messages | 20.1 | 🟢 **14.5** | 27.7 | n/a | n/a | n/a | 🔴 33.4 | n/a | n/a |

### Interpreters: size

<!-- chart: mail-interpreters-size unit="" title="mail (interpreters): size" caption="Apple M3 Ultra, 2026-12-21, load 8" -->
![mail (interpreters): size](../charts/mail-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 8 / 117 | 8 / 117 | 11 / 147 | n/a | n/a | n/a | 11 / 158 | n/a | n/a |

## llm

The client of `llm`, without a real provider: `bench/modules/llm/bench.py` (also `bench/run.py --modules llm`). Each program builds the request body, posts it, and reads the answer's text and usage; the stream sums the text pieces. Per request about 70 µs, nearly all of it the local HTTP round trip; the stream shows the cost of parsing server-sent events. The Fledge programs use the module, the others write the Anthropic JSON by hand.

Apple M3 Ultra, macOS 15.6, 2026-12-21, load about 10 (other agents); median of 5 runs. Client against a local Node mock of the Anthropic Messages API (bench/modules/llm/mock.mjs): 2,000 requests one after the other, each answer parsed; then one stream of 200,000 text_delta events (24 MB). Lua and LuaJIT have no HTTP client in their standard libraries.

### Compiled: run time, seconds

<!-- chart: llm-compiled-time unit=" s" title="llm (compiled): run time" caption="Apple M3 Ultra, 2026-12-21, load 10" -->
![llm (compiled): run time](../charts/llm-compiled-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 2,000 requests | 0.115 | 🟢 **0.109** | 🔴 0.119 | 0.113 |
| stream, 200,000 pieces | 🟢 **0.072** | 0.075 | 0.157 | 🔴 0.266 |

### Compiled: peak memory, MB

<!-- chart: llm-compiled-memory unit=" MB" title="llm (compiled): peak memory" caption="Apple M3 Ultra, 2026-12-21, load 10" -->
![llm (compiled): peak memory](../charts/llm-compiled-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| 2,000 requests | 5.8 | 6.1 | 🟢 **3.5** | 🔴 16.1 |
| stream, 200,000 pieces | 125.1 | 122.9 | 🟢 **9.2** | 🔴 310.5 |

### Compiled: size

<!-- chart: llm-compiled-size unit="" title="llm (compiled): size" caption="Apple M3 Ultra, 2026-12-21, load 10; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![llm (compiled): size](../charts/llm-compiled-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| binary, KB | 266 | 165 | 🔴 1627 | 🟢 **35** |
| source: lines / tokens | 21 / 206 | 21 / 206 | 60 / 760 | 120 / 1447 |

### Interpreters: run time, seconds

<!-- chart: llm-interpreters-time unit=" s" title="llm (interpreters): run time" caption="Apple M3 Ultra, 2026-12-21, load 10" -->
![llm (interpreters): run time](../charts/llm-interpreters-time.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 2,000 requests | 🟢 **0.119** | 0.127 | 0.196 | 🔴 0.341 | 0.175 | 0.244 | 0.313 | n/a | n/a |
| stream, 200,000 pieces | 0.091 | 0.122 | 🔴 0.520 | 0.171 | 🟢 **0.060** | 0.202 | 0.442 | n/a | n/a |

### Interpreters: peak memory, MB

<!-- chart: llm-interpreters-memory unit=" MB" title="llm (interpreters): peak memory" caption="Apple M3 Ultra, 2026-12-21, load 10" -->
![llm (interpreters): peak memory](../charts/llm-interpreters-memory.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 2,000 requests | 29.3 | 🟢 **17.4** | 18.1 | 🔴 165.9 | 31.2 | 23.5 | 23.6 | n/a | n/a |
| stream, 200,000 pieces | 🔴 144.4 | 133.5 | 🟢 **31.0** | 116.0 | 58.5 | 36.9 | 49.8 | n/a | n/a |

### Interpreters: size

<!-- chart: llm-interpreters-size unit="" title="llm (interpreters): size" caption="Apple M3 Ultra, 2026-12-21, load 10" -->
![llm (interpreters): size](../charts/llm-interpreters-size.svg)

| | fledge run | fledge interp | python | node | bun | php | ruby | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| source: lines / tokens | 21 / 206 | 21 / 206 | 38 / 518 | 39 / 577 | 39 / 577 | 43 / 723 | 48 / 553 | n/a | n/a |

## math, random, encoding, time, unicode

Each of these five has two kinds of tables: compiled (Fledge `build --release`, Fledge `build`, Rust with the crates
named, C where natural) and interpreters (`fledge run --interpret`, `fledge run` with its JIT as a reference,
Python 3.15, PHP 8.6, Node 22, Bun 1.4, Lua 5.5, LuaJIT 2.1, Ruby 4.0), each with the usual library for the task.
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

Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 7.6; best of 5 runs. 5 million points through sin, cos, tan, atan2, hypot, asin (trig), and pow, exp, the logarithms and rounding (explog). All compiled versions call libm; Node and Bun have their own sin and cos.

### Compiled: run time, seconds

<!-- chart: math-time unit=" s" title="math: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 7.6; best of 5 runs" -->
![math: run time, compiled](../charts/math-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| explog | 0.0856 | 🔴 0.0903 | 🟢 **0.081** | 0.0855 |
| trig | 0.0875 | 🔴 0.105 | 🟢 **0.0843** | 0.0872 |

### Compiled: peak memory, MB

<!-- chart: math-memory unit=" MB" title="math: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 7.6; best of 5 runs" -->
![math: peak memory, compiled](../charts/math-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| explog | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.3 | 🟢 **1.2** |
| trig | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |

### Compiled: size of the program, KB

<!-- chart: math-size unit=" KB" title="math: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 7.6; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![math: program size](../charts/math-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| explog | 35 | 38 | 🔴 425 | 🟢 **33** |
| trig | 35 | 38 | 🔴 425 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: math-interp-time unit=" s" title="math: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 7.6; best of 5 runs" -->
![math: run time, interpreters](../charts/math-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| explog | 1.11 | 0.0932 | 🔴 2.12 | 0.558 | 0.326 | 0.101 | 0.825 | 🟢 **0.0696** | 1.32 |
| trig | 1.18 | 0.117 | 🔴 1.91 | 0.47 | 0.244 | 0.13 | 0.708 | 🟢 **0.0933** | 1.21 |

### Interpreters: peak memory, MB

<!-- chart: math-interp-memory unit=" MB" title="math: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 7.6; best of 5 runs" -->
![math: peak memory, interpreters](../charts/math-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| explog | 6.5 | 12.2 | 10.4 | 22.1 | 🔴 37.1 | 24.8 | 🟢 **1.4** | 1.6 | 13.4 |
| trig | 6.6 | 12.4 | 10.3 | 22.0 | 🔴 37.3 | 24.3 | 🟢 **1.5** | 1.6 | 14.2 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| explog | 7 / 116 | 8 / 133 | 11 / 138 | 8 / 141 | 7 / 129 | 7 / 161 | 9 / 142 | 6 / 96 |
| trig | 7 / 103 | 8 / 112 | 11 / 127 | 6 / 97 | 7 / 113 | 6 / 113 | 8 / 127 | 6 / 92 |

## random

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0; median of 3 runs. 50 million random.int(1, 100) (ints) and random.f64() (floats); five shuffles of 10 million ints and a million picks (shuffle). Fledge and C: the same algorithm written out, xoshiro256** for ints and shuffle, xoshiro256+ for floats, as its authors advise for doubles; Rust: the standard small generator of rand 0.9 (SmallRng, xoshiro256++); the others their own generator. They print means, so the sequences need not agree.

### Compiled: run time, seconds

<!-- chart: random-time unit=" s" title="random: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.4; best of 5 runs" -->
![random: run time, compiled](../charts/random-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| floats | 0.0531 | 0.0507 | 🟢 **0.0484** | 🔴 0.0582 |
| ints | 🟢 **0.0583** | 🟢 **0.06** | 🔴 0.144 | 🟢 **0.0587** |
| shuffle | 🟢 **0.147** | 0.155 | 🔴 0.341 | 🟢 **0.15** |

### Compiled: peak memory, MB

<!-- chart: random-memory unit=" MB" title="random: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.4; best of 5 runs" -->
![random: peak memory, compiled](../charts/random-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| floats | 1.2 | 1.2 | 🔴 1.4 | 🟢 **1.1** |
| ints | 1.2 | 1.2 | 🔴 1.3 | 🟢 **1.1** |
| shuffle | 39.4 | 39.4 | 39.6 | 39.3 |

### Compiled: size of the program, KB

<!-- chart: random-size unit=" KB" title="random: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.4; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![random: program size](../charts/random-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| floats | 🟢 **34** | 38 | 🔴 425 | 🟢 **33** |
| ints | 🟢 **34** | 54 | 🔴 425 | 🟢 **33** |
| shuffle | 69 | 91 | 🔴 425 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: random-interp-time unit=" s" title="random: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.4; best of 5 runs" -->
![random: run time, interpreters](../charts/random-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| floats | 0.618 | 🟢 **0.0535** | 🔴 3.45 | 0.904 | 0.295 | 🟢 **0.0541** | 0.992 | 0.253 | 3 |
| ints | 2.15 | 🟢 **0.0629** | 🔴 8.99 | 0.927 | 0.315 | 0.0743 | 1.4 | 0.26 | 6.36 |
| shuffle | 0.24 | 🟢 **0.155** | 🔴 16.8 | 1.14 | 1.03 | 0.361 | 4.31 | 0.617 | 2.07 |

### Interpreters: peak memory, MB

<!-- chart: random-interp-memory unit=" MB" title="random: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.4; best of 5 runs" -->
![random: peak memory, interpreters](../charts/random-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| floats | 4.4 | 6.2 | 10.8 | 22.4 | 🔴 38.3 | 24.0 | 🟢 **1.5** | 1.6 | 14.5 |
| ints | 5.2 | 6.2 | 10.8 | 22.2 | 🔴 38.1 | 24.2 | 🟢 **1.5** | 1.6 | 14.3 |
| shuffle | 🟢 **43.1** | 🟢 **44.4** | 🔴 393.3 | 175.2 | 115.6 | 154.7 | 238.0 | 129.7 | 98.6 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| floats | 8 / 56 | 11 / 102 | 26 / 333 | 7 / 50 | 8 / 79 | 6 / 60 | 6 / 56 | 5 / 44 |
| ints | 8 / 53 | 11 / 100 | 34 / 410 | 7 / 50 | 8 / 74 | 6 / 67 | 6 / 57 | 5 / 44 |
| shuffle | 12 / 71 | 16 / 170 | 46 / 562 | 10 / 74 | 11 / 111 | 17 / 183 | 14 / 149 | 7 / 62 |

## encoding

Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.9; best of 5 runs (`--min`, other agents were running). Base64 and hex of 32 MB and back (Rust: crates base64 0.22, hex 0.4); 4 million u32 and f64 to bytes and back (numbers: Fledge reads them out of its `[u8]` buffer with `encoding.get_le` and `get_be`, as C and Rust read theirs). Lua has neither base64 nor hex; LuaJIT has no string.pack.

ASM: base64 and hex have hand-written vector code both ways (std/encoding.c): NEON on ARM64 (vld3/vst4 and table lookups for base64, vst2/vld2 for hex), AVX2 for base64 and SSE2 for hex on x86-64, chosen at start; plain C does the rest of each text and reports errors. `fledge --release no-asm` is the same program with `FLEDGE_NO_ASM=1`: base64 0.048 -> 0.030 s, hex 0.075 -> 0.032 s. `fledge` (fast build) links the same runtime library and gains as much.

### Compiled: run time, seconds

<!-- chart: encoding-time unit=" s" title="encoding: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.9; best of 5 runs" -->
![encoding: run time, compiled](../charts/encoding-time.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| base64 | 🟢 **0.0183** | 🔴 0.0375 | 🟢 **0.0178** | 0.0314 | 0.0336 |
| hex | 🟢 **0.0207** | 0.0652 | 0.0214 | 🔴 0.401 | 0.0635 |
| numbers | 🟢 **0.0123** | 0.0144 | 🔴 0.0753 | 0.0142 | 0.0163 |

### Compiled: peak memory, MB

<!-- chart: encoding-memory unit=" MB" title="encoding: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.9; best of 5 runs" -->
![encoding: peak memory, compiled](../charts/encoding-memory.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| base64 | 108.0 | 108.0 | 108.0 | 108.1 | 107.8 |
| hex | 🟢 **129.3** | 🟢 **129.3** | 🟢 **129.3** | 🔴 137.5 | 🟢 **129.2** |
| numbers | 🟢 **47.0** | 🟢 **47.0** | 🟢 **47.0** | 🔴 55.2 | 🟢 **46.9** |

### Compiled: size of the program, KB

<!-- chart: encoding-size unit=" KB" title="encoding: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.9; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![encoding: program size](../charts/encoding-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| base64 | 70 | 92 | 🔴 446 | 🟢 **33** |
| hex | 70 | 91 | 🔴 445 | 🟢 **33** |
| numbers | 37 | 74 | 🔴 425 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: encoding-interp-time unit=" s" title="encoding: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.9; best of 5 runs" -->
![encoding: run time, interpreters](../charts/encoding-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| base64 | 🟢 **0.0212** | 0.0229 | 0.0474 | 0.0629 | 0.0663 | 0.0258 | – | 🔴 0.082 |
| hex | 🟢 **0.0233** | 0.0247 | 0.056 | 0.116 | 0.0993 | 0.029 | – | 🔴 0.324 |
| numbers | 0.881 | 0.0825 | 🔴 2.08 | 0.646 | 0.108 | 🟢 **0.026** | 1.77 | 1.35 |

### Interpreters: peak memory, MB

<!-- chart: encoding-interp-memory unit=" MB" title="encoding: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 9.9; best of 5 runs" -->
![encoding: peak memory, interpreters](../charts/encoding-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| base64 | 🟢 **114.2** | 120.8 | 🟢 **117.0** | 128.8 | 🔴 138.8 | 129.2 | – | 129.8 |
| hex | 🟢 **135.3** | 142.8 | 🟢 **138.1** | 150.0 | 🔴 160.5 | 150.5 | – | 🔴 158.5 |
| numbers | 🟢 **53.2** | 60.4 | 🔴 1102.3 | 373.7 | 85.1 | 71.0 | 342.2 | 59.5 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| base64 | 6 / 57 | 10 / 131 | 56 / 869 | 6 / 68 | 5 / 75 | 5 / 79 | – | 5 / 49 |
| hex | 6 / 57 | 8 / 115 | 31 / 415 | 6 / 65 | 5 / 73 | 5 / 79 | – | 5 / 51 |
| numbers | 18 / 164 | 18 / 206 | 29 / 351 | 16 / 150 | 15 / 195 | 13 / 158 | 15 / 142 | 11 / 113 |

## time

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.7; median of 3 runs. A million times formatted (format) and parsed with offsets (parse); 10 million readings of each clock (now). Rust: chrono 0.4; C: strftime, strptime, timegm of the system, slow on macOS. Lua has no clock in milliseconds and no parser.

### Compiled: run time, seconds

<!-- chart: time-time unit=" s" title="time: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.6; best of 5 runs" -->
![time: run time, compiled](../charts/time-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| format | 🟢 **0.0692** | 0.0764 | 0.333 | 🔴 0.425 |
| now | 0.36 | 🟢 **0.345** | 🔴 0.401 | 🟢 **0.355** |
| parse | 🟢 **0.0543** | 0.0721 | 0.174 | 🔴 5.37 |

### Compiled: peak memory, MB

<!-- chart: time-memory unit=" MB" title="time: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.6; best of 5 runs" -->
![time: peak memory, compiled](../charts/time-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| format | 🟢 **1.2** | 1.3 | 🔴 2.0 | 1.4 |
| now | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |
| parse | 🔴 88.2 | 🔴 88.2 | 25.3 | 🟢 **1.3** |

### Compiled: size of the program, KB

<!-- chart: time-size unit=" KB" title="time: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.6; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![time: program size](../charts/time-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| format | 68 | 89 | 🔴 461 | 🟢 **33** |
| now | 35 | 56 | 🔴 426 | 🟢 **33** |
| parse | 87 | 74 | 🔴 484 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: time-interp-time unit=" s" title="time: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.6; best of 5 runs" -->
![time: run time, interpreters](../charts/time-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| format | 0.122 | 🟢 **0.0806** | 🔴 1.88 | 0.381 | 0.364 | 0.173 | 🔴 1.84 | 0.516 | 1.19 |
| now | 0.558 | 🟢 **0.346** | 🔴 2.58 | 0.425 | 0.596 | 0.565 | – | – | 1.44 |
| parse | 0.167 | 🟢 **0.0769** | 3.94 | 0.554 | 0.299 | 0.189 | – | – | 🔴 4.73 |

### Interpreters: peak memory, MB

<!-- chart: time-interp-memory unit=" MB" title="time: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 14.6; best of 5 runs" -->
![time: peak memory, interpreters](../charts/time-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| format | 🔴 43.3 | 10.9 | 11.7 | 22.5 | 40.1 | 40.1 | 2.4 | 🟢 **1.9** | 16.2 |
| now | 🟢 **4.6** | 10.7 | 10.1 | 22.3 | 🔴 39.4 | 24.5 | – | – | 14.7 |
| parse | 92.3 | 97.2 | 🟢 **14.1** | 115.0 | 🔴 209.3 | 173.1 | – | – | 16.9 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| format | 10 / 82 | 12 / 127 | 15 / 149 | 9 / 90 | 9 / 125 | 14 / 333 | 7 / 82 | 7 / 74 |
| now | 16 / 71 | 18 / 132 | 17 / 146 | 13 / 66 | 15 / 107 | 14 / 88 | – | 10 / 65 |
| parse | 9 / 97 | 10 / 133 | 22 / 211 | 5 / 80 | 6 / 75 | 6 / 103 | – | 4 / 64 |

## unicode

Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.1; best of 5 runs. Upper and lower case of 16 MB in nine scripts (case), NFC of the same text decomposed (nfc), code points, display width and letters (count). Rust: std, unicode-normalization 0.1, unicode-width 0.2. C and Lua have no Unicode tables without a library such as ICU.

### Compiled: run time, seconds

<!-- chart: unicode-time unit=" s" title="unicode: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.1; best of 5 runs" -->
![unicode: run time, compiled](../charts/unicode-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| case | 🟢 **0.101** | 0.125 | 🔴 0.216 |
| count | 🟢 **0.134** | 0.188 | 🔴 0.199 |
| nfc | 🟢 **0.0974** | 0.114 | 🔴 0.195 |

### Compiled: peak memory, MB

<!-- chart: unicode-memory unit=" MB" title="unicode: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.1; best of 5 runs" -->
![unicode: peak memory, compiled](../charts/unicode-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| case | 49.3 | 49.3 | 49.4 |
| count | 17.3 | 17.3 | 17.5 |
| nfc | 35.7 | 35.8 | 35.9 |

### Compiled: size of the program, KB

<!-- chart: unicode-size unit=" KB" title="unicode: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.1; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![unicode: program size](../charts/unicode-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| case | 🟢 **116** | 187 | 🔴 447 |
| count | 🟢 **84** | 106 | 🔴 463 |
| nfc | 🟢 **148** | 187 | 🔴 560 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: unicode-interp-time unit=" s" title="unicode: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.1; best of 5 runs" -->
![unicode: run time, interpreters](../charts/unicode-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| case | 0.196 | 🟢 **0.129** | 0.194 | 0.256 | 0.289 | 0.18 | 🔴 0.315 |
| count | 0.748 | 🟢 **0.19** | 🔴 0.9 | 0.247 | – | – | – |
| nfc | 0.156 | 🟢 **0.117** | 0.363 | 0.237 | 0.216 | 0.155 | 🔴 1.13 |

### Interpreters: peak memory, MB

<!-- chart: unicode-interp-memory unit=" MB" title="unicode: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.1; best of 5 runs" -->
![unicode: peak memory, interpreters](../charts/unicode-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| case | 🟢 **55.2** | 61.5 | 🔴 227.5 | 🟢 **54.1** | 128.9 | 86.3 | 78.5 |
| count | 🟢 **23.2** | 29.3 | 🔴 68.5 | 38.5 | – | – | – |
| nfc | 🟢 **41.6** | 47.8 | 🔴 169.5 | 85.6 | 154.4 | 87.8 | 52.2 |

### Size of the source: lines / tokens

| | fledge | rust | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|---:|
| case | 6 / 53 | 8 / 106 | 6 / 68 | 3 / 63 | 2 / 63 | 2 / 38 |
| count | 9 / 71 | 8 / 129 | 5 / 80 | 3 / 79 | – | – |
| nfc | 2 / 29 | 7 / 94 | 3 / 54 | 2 / 39 | 2 / 50 | 1 / 33 |

## vector

`particles` moves 200,000 particles for 100 steps. Each step adds and scales vectors, normalizes velocity,
takes a dot product and checks for a bounce. `transform` projects a million points across 100 frames. Each
frame builds a model matrix from a quaternion, a view matrix with `look_at` and a projection matrix.

The compiled programs use f32 components. Fledge stores the built-in `vec3` and `mat4` values inline in
arrays (spec/values.md). The benchmark allocates those arrays at the known input size. C passes structs of
`float` by value and uses `-ffp-contract=off`, as Fledge does. Rust uses glam's Vec3, Mat4 and Quat.
All programs accumulate sums in f64.

On macOS, clang and rustc can combine sin and cos into a single sincos call. Fledge calls sinf and cosf
separately in every mode. The last bits of `transform` can therefore differ. The compiled checks use a
relative tolerance of 1e-6.

The interpreter table uses one fifth of both counts and includes the Fledge JIT for reference. Python, PHP,
Node.js, Bun, Lua, LuaJIT and Ruby use f64 and small vector classes (a metatable in Lua and a Struct in Ruby).
The checks against Fledge use a relative tolerance of 1e-5.

Run with `python3 bench/modules/vector/bench.py 5 --min`. Time and memory are the best of five runs.
The source is revision `c913548d`. The run took place on 2026-12-21 at about 13:30 MSK on an Apple M3
Ultra with macOS 15.6. Unity and other test processes were active in the background. The load averages
were 6.6 for the compiled tables and 6.7 for the interpreter tables.

The toolchains were Apple clang 17, rustc 1.99.1 and glam 0.29.3. The other runtimes were Python 3.15.2,
PHP 8.6.1, Node.js 26.14.0, Bun 1.4.5, Lua 5.5.1, LuaJIT 2.1 and Ruby 4.0.10.

### vector: run time, seconds

<!-- chart: vector-run-time unit=" s" title="vector: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.6" -->
![vector: run time, seconds](../charts/vector-run-time.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| particles, 200k x 100 | 🟢 **0.0236** | 🔴 0.0769 | 🟢 **0.0239** | 0.0722 |
| transform, 1000k x 100 | 🟢 **0.0946** | 🔴 0.254 | 🟢 **0.0934** | 0.111 |

### vector: peak memory, MB

<!-- chart: vector-memory unit=" MB" title="vector: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.6" -->
![vector: peak memory, MB](../charts/vector-memory.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| particles | 6.8 | 🔴 7.4 | 🟢 **5.8** | 6.0 |
| transform | 13.7 | 🔴 16.5 | 🟢 **12.6** | 🟢 **12.8** |

### vector: size of the program, KB

<!-- chart: vector-size unit=" KB" title="vector: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.6; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![vector: size of the program, KB](../charts/vector-size.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| vec | 54 | 56 | 🟢 **33** | 🔴 443 |

### vector: size of the source

<!-- chart: vector-source unit="" title="vector: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.6" -->
![vector: size of the source](../charts/vector-source.svg)

| | fledge --release | c | rust glam |
|---|---:|---:|---:|
| lines | 🟢 **45** | 🔴 95 | 49 |
| tokens | 🟢 **673** | 🔴 2104 | 836 |

### vector, interpreters: run time, seconds

<!-- chart: vector-interp-run-time unit=" s" title="vector, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.7" -->
![vector, interpreters: run time, seconds](../charts/vector-interp-run-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| particles, 40k x 20 | 0.206 | 🟢 **0.0126** | 1.33 | 0.591 | 0.179 | 0.0731 | 🔴 2.15 | 0.105 | 1.19 |
| transform, 200k x 20 | 0.487 | 🟢 **0.0202** | 🔴 2.03 | 0.485 | 0.0979 | 0.0366 | 0.733 | 0.0279 | 1.52 |

### vector, interpreters: peak memory, MB

<!-- chart: vector-interp-memory unit=" MB" title="vector, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.7" -->
![vector, interpreters: peak memory, MB](../charts/vector-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| particles | 🟢 **10.4** | 18.5 | 22.1 | 32.7 | 🔴 132.8 | 67.2 | 44.2 | 47.8 | 22.8 |
| transform | 🟢 **13.5** | 20.5 | 41.5 | 46.9 | 🔴 92.5 | 45.4 | 33.8 | 37.3 | 29.2 |

### vector, interpreters: size of the source

<!-- chart: vector-interp-source unit="" title="vector, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 6.7" -->
![vector, interpreters: size of the source](../charts/vector-interp-source.svg)

| | fledge interp | python | php | node | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| lines | 🟢 **45** | 65 | 67 | 64 | 🔴 78 | 72 |
| tokens | 🟢 **673** | 1488 | 🔴 2091 | 1645 | 1652 | 1440 |

## image

A 4000 x 3000 picture with gradients, stripes and noise (gen.fdg), as PNG (30 MB) and JPEG (5 MB). `resize`,
`png-write` and `jpeg-write` read the JPEG first. Fledge uses stb_image (with the system's zlib to read PNG) and
stb_image_write, its own resize (triangle filter) and its own PNG encoder (std/lib/png.c); `c stb` is stb as it
comes; Rust is the image crate. Interpreters: Python with Pillow 12.3, PHP with GD; Node.js, Lua and Ruby have no
image library of their own and are left out. The interpreter rows show that the work is in the libraries:
Fledge's interpreter calls the same C code.

`jpeg-write` uses quality 91, where all of them keep the colour at full resolution (4:4:4), so its rows compare equal
work.

The PNG files differ: Fledge 25.6 MB as RGB (29.8 MB with alpha; zlib at level 2 gives 27.8 MB), Pillow 24.8 MB, the image crate (fast mode)
31.9 MB, plain stb 36 MB. C has no `resize`: stb_image_resize2 is not vendored.

Size of PNG files by kind of picture, as multiples of stb's writer with zlib at level 2, which Fledge used before; all
encoders at their defaults. These are the pictures Fledge's encoder was tuned on. Every file of Fledge was decoded with
Python's zlib and with libpng and gave the same pixels. Times follow: those of 2026-12-19 were taken while another
program used the processor, and are left out.

Everyone writes RGB for opaque pictures, as one would who knows that they are opaque. This is the comparison that
counts. Fledge finds that out by itself; with alpha its files were up to 1.9 times as large (photos 1.1 to 1.2 times).
Fledge's files are smaller than those of stb and Rust in every row. Pillow and GD use zlib at level 6 and search
longer: one of them is smaller in every row but two, by 1 to 7% on the Kodak photos.

| Picture | Fledge | plain stb | Pillow | Rust `image` | PHP GD | smallest |
|---|---:|---:|---:|---:|---:|---|
| 8 Kodak photos, 768 x 512 | 0.84-1.00 | 1.12-1.20 | 0.81-0.95 | 0.87-1.12 | 0.80-0.97 | PHP GD 5 of 8, Pillow 3 of 8 |
| 7 desktop pictures of macOS | 0.60-0.78 | 1.07-1.21 | 0.76-0.83 | 0.75-0.85 | 0.72-0.78 | Fledge 7 of 7 |
| this benchmark's picture, read from the JPEG | 0.92 | 🔴 1.21 | 🟢 **0.89** | 1.10 | 0.92 | Pillow |
| the same before JPEG: stripes and noise | 1.14 | 1.29 | 🟢 **0.85** | 🔴 1.35 | 1.03 | Pillow |
| photo with sensor noise, made, 1600 x 1200 | 🟢 **0.87** | 🔴 1.30 | 0.90 | 1.21 | 🟢 **0.88** | Fledge |
| page of text, 1600 x 2200 | 0.89 | 0.98 | 🟢 **0.79** | 🔴 2.62 | 0.82 | Pillow |
| user interface, 2880 x 1800, dark and light | 0.78-0.79 | 0.99-1.00 | 0.74 | 1.40-1.45 | 0.75-0.76 | Pillow 2 of 2 |
| smooth gradients | 0.51-0.71 | 0.81-0.97 | 0.45-0.55 | 3.29-5.39 | 0.37-0.58 | PHP GD 1 of 2, Pillow 1 of 2 |
| one small tile repeated | 0.68-0.77 | 0.99-1.11 | 0.81-0.85 | 22.11-45.13 | 0.68-0.76 | PHP GD 2 of 2 |
| sprites with soft edges (transparent), 1600 x 1200 | 0.92 | 0.99 | 🟢 **0.76** | 🔴 2.25 | 0.79 | Pillow |

The same RGBA pixels given to everyone (GD keeps alpha). Fledge alone leaves out the alpha of opaque pictures here:

| Picture | Fledge | plain stb | Pillow | Rust `image` | PHP GD | smallest |
|---|---:|---:|---:|---:|---:|---|
| 8 Kodak photos, 768 x 512 | 0.84-1.00 | 1.26-1.34 | 0.90-0.98 | 0.99-1.23 | 0.90-1.08 | Fledge 6 of 8, Pillow 2 of 8 |
| 7 desktop pictures of macOS | 0.60-0.78 | 1.24-1.37 | 0.87-0.95 | 0.88-1.02 | 0.83-0.89 | Fledge 7 of 7 |
| this benchmark's picture, read from the JPEG | 🟢 **0.92** | 🔴 1.36 | 🟢 **0.94** | 1.21 | 1.03 | Fledge |
| the same before JPEG: stripes and noise | 1.14 | 1.38 | 🟢 **0.85** | 🔴 1.48 | 1.06 | Pillow |
| photo with sensor noise, made, 1600 x 1200 | 🟢 **0.87** | 🔴 1.41 | 0.97 | 1.36 | 0.92 | Fledge |
| page of text, 1600 x 2200 | 0.89 | 1.12 | 🟢 **0.80** | 🔴 2.80 | 0.92 | Pillow |
| user interface, 2880 x 1800, dark and light | 0.78-0.79 | 1.17-1.19 | 0.77 | 1.52-1.58 | 0.83-0.84 | Pillow 2 of 2 |
| smooth gradients | 0.51-0.71 | 1.01-1.26 | 0.65-0.75 | 3.45-5.40 | 0.47-0.73 | PHP GD 1 of 2, Fledge 1 of 2 |
| one small tile repeated | 0.68-0.77 | 1.33-1.44 | 0.93-1.00 | 24.20-60.17 | 0.81-0.89 | Fledge 2 of 2 |
| sprites with soft edges (transparent), 1600 x 1200 | 0.92 | 0.99 | 🟢 **0.76** | 🔴 2.25 | 0.79 | Pillow |

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.10 (Pillow), PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 4.0). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-21 at revision `c913548d`, load 15-18 (other agents and Unity); median of 5 runs (`bench.py 5`).

### image: run time, seconds

<!-- chart: image-run-time unit=" s" title="image: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 17.8" -->
![image: run time, seconds](../charts/image-run-time.svg)

| | fledge --release | fledge | c stb | rust image |
|---|---:|---:|---:|---:|
| png-read | 0.0974 | 0.0983 | 🔴 0.207 | 🟢 **0.0755** |
| jpeg-read | 🟢 **0.0472** | 🟢 **0.046** | 🔴 0.0988 | 0.0536 |
| resize | 🟢 **0.064** | 🟢 **0.0647** | – | 🔴 0.138 |
| png-write | 🟢 **0.105** | 🟢 **0.105** | 🔴 1.73 | 0.12 |
| jpeg-write | 🟢 **0.123** | 🟢 **0.123** | 🔴 0.256 | 0.207 |

### image: peak memory, MB

<!-- chart: image-memory unit=" MB" title="image: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 17.8" -->
![image: peak memory, MB](../charts/image-memory.svg)

| | fledge --release | fledge | c stb | rust image |
|---|---:|---:|---:|---:|
| png-read | 🟢 **47** | 🟢 **47** | 🔴 106 | 82 |
| jpeg-read | 🟢 **51** | 🟢 **51** | 64 | 🔴 88 |
| resize | 🟢 **65** | 68 | – | 🔴 239 |
| png-write | 🟢 **106** | 🟢 **106** | 🔴 193 | 126 |
| jpeg-write | 🟢 **65** | 🟢 **65** | 70 | 🔴 94 |

### image: size of the program, KB

<!-- chart: image-size unit=" KB" title="image: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 17.8; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![image: size of the program, KB](../charts/image-size.svg)

| | fledge --release | fledge | c stb | rust image |
|---|---:|---:|---:|---:|
| img | 234 | 245 | 🟢 **208** | 🔴 1242 |

### image: size of the source

<!-- chart: image-source unit="" title="image: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 17.8" -->
![image: size of the source](../charts/image-source.svg)

| | fledge --release | c stb | rust image |
|---|---:|---:|---:|
| lines | 🟢 **15** | 🔴 33 | 27 |
| tokens | 🟢 **206** | 🔴 446 | 414 |

### image, interpreters: run time, seconds

<!-- chart: image-interp-run-time unit=" s" title="image, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 14.7" -->
![image, interpreters: run time, seconds](../charts/image-interp-run-time.svg)

| | fledge interp | fledge run | python | php |
|---|---:|---:|---:|---:|
| png-read | 🟢 **0.101** | 🟢 **0.103** | 🔴 0.201 | 0.158 |
| jpeg-read | 🟢 **0.049** | 0.0509 | 0.0898 | 🔴 0.102 |
| resize | 🟢 **0.0657** | 🟢 **0.0673** | 🔴 0.172 | 0.133 |
| png-write | 🟢 **0.107** | 🟢 **0.109** | 0.871 | 🔴 1.4 |
| jpeg-write | 🟢 **0.126** | 🟢 **0.129** | 0.147 | 🔴 0.164 |

### image, interpreters: peak memory, MB

<!-- chart: image-interp-memory unit=" MB" title="image, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 14.7" -->
![image, interpreters: peak memory, MB](../charts/image-interp-memory.svg)

| | fledge interp | fledge run | python | php |
|---|---:|---:|---:|---:|
| png-read | 🟢 **53.4** | 60.7 | 🔴 107.5 | 103.7 |
| jpeg-read | 🟢 **59.3** | 65.6 | 🔴 107.2 | 69.7 |
| resize | 🟢 **73.8** | 80.6 | 🔴 147.5 | 84.4 |
| png-write | 🟢 **112.3** | 124.2 | 117.1 | 🔴 133.4 |
| jpeg-write | 🟢 **68.8** | 78.6 | 🔴 115.1 | 85.3 |

### image, interpreters: size of the source

<!-- chart: image-interp-source unit="" title="image, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 14.7" -->
![image, interpreters: size of the source](../charts/image-interp-source.svg)

| | fledge interp | python | php |
|---|---:|---:|---:|
| lines | 🟢 **15** | 🔴 18 | 🟢 **15** |
| tokens | 🟢 **206** | 🔴 260 | 🔴 265 |

## audio

`tones`: one-second tones (sine, square, saw, triangle) made and summed. `mix`: one-second sounds placed into a
60-second stereo track at 44.1 kHz, then halved. Compiled: 1000 tones, 48000 sounds, plain loops over f32 in C and
Rust. Interpreters: 100 tones and 1200 sounds; Python uses numpy, Node.js and Bun Float32Array, PHP, Lua and Ruby
plain arrays of doubles (so their totals round differently and are not compared).

The Fledge program is large because miniaudio comes with the module. `tones` keeps 189 MB: the runtime does not
free big arrays at the end of a loop round, so all 1000 tones stay until the end.

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.10 (numpy), PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 4.0). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-18, load 19-31 (other agents); best of 5 runs (`bench.py 5 --min`), re-measured after all merges.

### audio: run time, seconds

<!-- chart: audio-run-time unit=" s" title="audio: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.6" -->
![audio: run time, seconds](../charts/audio-run-time.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| tones, 1000 | 🔴 0.158 | 🟢 **0.155** | 🟢 **0.154** | 🟢 **0.152** |
| mix, 48000 | 🔴 0.41 | 🔴 0.413 | 🔴 0.415 | 🟢 **0.38** |

### audio: peak memory, MB

<!-- chart: audio-memory unit=" MB" title="audio: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.6" -->
![audio: peak memory, MB](../charts/audio-memory.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| tones | 3.2 | 🔴 3.9 | 🟢 **1.3** | 3.0 |
| mix | 22.9 | 23.0 | 22.8 | 23.0 |

### audio: size of the program, KB

<!-- chart: audio-size unit=" KB" title="audio: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.6; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![audio: size of the program, KB](../charts/audio-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| snd | 68 | 🔴 453 | 🟢 **33** | 🔴 444 |

### audio: size of the source

<!-- chart: audio-source unit="" title="audio: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.6" -->
![audio: size of the source](../charts/audio-source.svg)

| | fledge --release | c | rust |
|---|---:|---:|---:|
| lines | 🟢 **31** | 🔴 56 | 51 |
| tokens | 🟢 **304** | 🔴 675 | 604 |

### audio, interpreters: run time, seconds

<!-- chart: audio-interp-run-time unit=" s" title="audio, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.3" -->
![audio, interpreters: run time, seconds](../charts/audio-interp-run-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| tones, 100 | 0.0391 | 🟢 **0.0221** | 0.102 | 0.171 | 0.0758 | 0.0494 | 0.307 | 0.0474 | 🔴 0.503 |
| mix, 1200 | 0.0445 | 🟢 **0.0244** | 0.158 | 1.14 | 0.142 | 0.0973 | 2.4 | 0.0972 | 🔴 6.55 |

### audio, interpreters: peak memory, MB

<!-- chart: audio-interp-memory unit=" MB" title="audio, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.3" -->
![audio, interpreters: peak memory, MB](../charts/audio-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| tones | 🟢 **6.5** | 11.0 | 24.1 | 23.4 | 🔴 57.4 | 43.0 | 18.5 | 14.6 | 49.3 |
| mix | 🟢 **26.5** | 32.3 | 47.3 | 🔴 190.3 | 61.4 | 52.3 | 126.7 | 69.8 | 58.2 |

### audio, interpreters: size of the source

<!-- chart: audio-interp-source unit="" title="audio, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.3" -->
![audio, interpreters: size of the source](../charts/audio-interp-source.svg)

| | fledge interp | python | php | node | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| lines | 31 | 🟢 **24** | 36 | 42 | 🔴 45 | 36 |
| tokens | 🟢 **304** | 387 | 🔴 571 | 544 | 511 | 348 |

## window

Drawing into a 1280 x 720 framebuffer offscreen. `shapes`: clear, 300 rectangles, 100 lines and 50 filled circles
a frame. `sprites`: clear and 400 sprites of 32 x 32 with alpha a frame. Compiled: 1000 frames; C and Rust draw by
the same rules in plain loops. Interpreters: 20 frames; Node.js, Bun, Lua, LuaJIT and Ruby use the same rules in
plain loops, Python Pillow's ImageDraw and PHP GD, which draw by their own rules and are not compared.

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.10 (Pillow), PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 4.0). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-18, load 31 (other agents); best of 5 runs (`bench.py 5 --min`), re-measured after all merges.

### window: run time, seconds

<!-- chart: window-run-time unit=" s" title="window: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.4" -->
![window: run time, seconds](../charts/window-run-time.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| shapes, 1000 frames | 🔴 0.28 | 🔴 0.283 | 🟢 **0.23** | 0.242 |
| sprites, 1000 frames | 🟢 **0.794** | 🟢 **0.781** | 0.83 | 🔴 0.873 |

### window: time per frame, ms

<!-- chart: window-per-frame unit=" ms" title="window: time per frame, ms" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.4" -->
![window: time per frame, ms](../charts/window-per-frame.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| shapes | 🔴 0.28 | 🔴 0.28 | 🟢 **0.23** | 0.24 |
| sprites | 🟢 **0.79** | 🟢 **0.78** | 0.83 | 🔴 0.87 |

### window: peak memory, MB

<!-- chart: window-memory unit=" MB" title="window: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.4" -->
![window: peak memory, MB](../charts/window-memory.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| shapes | 🔴 6.3 | 🔴 6.2 | 🟢 **4.7** | 4.9 |
| sprites | 🔴 5.4 | 🔴 5.5 | 🟢 **4.7** | 4.9 |

### window: size of the program, KB

<!-- chart: window-size unit=" KB" title="window: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.4; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![window: size of the program, KB](../charts/window-size.svg)

| | fledge --release | fledge | c | rust |
|---|---:|---:|---:|---:|
| draw | 70 | 245 | 🟢 **33** | 🔴 443 |

### window: size of the source

<!-- chart: window-source unit="" title="window: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.4" -->
![window: size of the source](../charts/window-source.svg)

| | fledge --release | c | rust |
|---|---:|---:|---:|
| lines | 🟢 **36** | 77 | 🔴 111 |
| tokens | 🟢 **391** | 🔴 1309 | 🔴 1342 |

### window, interpreters: run time, seconds

<!-- chart: window-interp-run-time unit=" s" title="window, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.6" -->
![window, interpreters: run time, seconds](../charts/window-interp-run-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| shapes, 20 frames | 0.0397 | 🟢 **0.0182** | 0.0543 | 0.208 | 0.157 | 0.105 | 🔴 1.33 | 0.102 | 0.564 |
| sprites, 20 frames | 0.0485 | 🟢 **0.0271** | 0.0655 | 0.188 | 0.177 | 0.143 | 2.81 | 0.16 | 🔴 4.17 |

### window, interpreters: peak memory, MB

<!-- chart: window-interp-memory unit=" MB" title="window, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.6" -->
![window, interpreters: peak memory, MB](../charts/window-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| shapes | 🟢 **9.1** | 14.8 | 26.7 | 26.5 | 47.4 | 50.3 | 69.8 | 33.8 | 🔴 73.2 |
| sprites | 🟢 **8.9** | 13.9 | 27.1 | 26.4 | 42.6 | 32.7 | 🔴 70.0 | 33.8 | 44.0 |

### window, interpreters: size of the source

<!-- chart: window-interp-source unit="" title="window, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.6" -->
![window, interpreters: size of the source](../charts/window-interp-source.svg)

| | fledge interp | python | php | node | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| lines | 36 | 🟢 **25** | 34 | 56 | 🔴 80 | 64 |
| tokens | 🟢 **391** | 471 | 628 | 🔴 1204 | 1130 | 919 |

## terminal

`style`: 1M texts made bold green and a number on blue, then the codes stripped again and the bytes counted.
`progress`: 1M progress bars of 40 cells. C uses snprintf, Rust the colored and strip-ansi-escapes crates; the
interpreters put ANSI codes in strings and strip them with a regex (Lua a pattern).

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.15, PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 4.0). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-21 at revision `c913548d`, load 5.5-5.8 (other agents and Unity); median of 5 runs (`bench.py 5`).

### terminal: run time, seconds

<!-- chart: terminal-run-time unit=" s" title="terminal: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 5.8" -->
![terminal: run time, seconds](../charts/terminal-run-time.svg)

| | fledge --release | fledge | c | rust colored |
|---|---:|---:|---:|---:|
| style, 1M | 🟢 **0.0875** | 0.124 | 0.108 | 🔴 1.21 |
| progress, 1M | 🟢 **0.0213** | 0.0245 | 0.0863 | 🔴 0.17 |

### terminal: peak memory, MB

<!-- chart: terminal-memory unit=" MB" title="terminal: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 5.8" -->
![terminal: peak memory, MB](../charts/terminal-memory.svg)

| | fledge --release | fledge | c | rust colored |
|---|---:|---:|---:|---:|
| style | 1.3 | 1.3 | 🟢 **1.2** | 🔴 1.9 |
| progress | 1.3 | 1.3 | 🟢 **1.1** | 🔴 1.6 |

### terminal: size of the program, KB

<!-- chart: terminal-size unit=" KB" title="terminal: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 5.8; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![terminal: size of the program, KB](../charts/terminal-size.svg)

| | fledge --release | fledge | c | rust colored |
|---|---:|---:|---:|---:|
| term | 86 | 92 | 🟢 **33** | 🔴 468 |

### terminal: size of the source

<!-- chart: terminal-source unit="" title="terminal: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 5.8" -->
![terminal: size of the source](../charts/terminal-source.svg)

| | fledge --release | c | rust colored |
|---|---:|---:|---:|
| lines | 🟢 **16** | 🔴 33 | 19 |
| tokens | 🟢 **134** | 🔴 378 | 283 |

### terminal, interpreters: run time, seconds

<!-- chart: terminal-interp-run-time unit=" s" title="terminal, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 5.5" -->
![terminal, interpreters: run time, seconds](../charts/terminal-interp-run-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| style, 1M | 0.455 | 0.165 | 0.717 | 0.243 | 0.317 | 🟢 **0.134** | 0.809 | 0.649 | 🔴 1.63 |
| progress, 1M | 0.059 | 🟢 **0.0295** | 0.502 | 0.178 | 0.145 | 0.0941 | 0.521 | 0.0352 | 🔴 0.663 |

### terminal, interpreters: peak memory, MB

<!-- chart: terminal-interp-memory unit=" MB" title="terminal, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 5.5" -->
![terminal, interpreters: peak memory, MB](../charts/terminal-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| style | 7.1 | 13.8 | 9.1 | 22.4 | 🔴 67.1 | 52.7 | 🟢 **1.7** | 🟢 **1.7** | 14.7 |
| progress | 7.1 | 14.0 | 8.8 | 22.0 | 37.4 | 🔴 49.2 | 1.7 | 🟢 **1.6** | 14.1 |

### terminal, interpreters: size of the source

<!-- chart: terminal-interp-source unit="" title="terminal, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 5.5" -->
![terminal, interpreters: size of the source](../charts/terminal-interp-source.svg)

| | fledge interp | python | php | node | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| lines | 🔴 16 | 🟢 **13** | 14 | 🟢 **13** | 🟢 **13** | 14 |
| tokens | 🟢 **134** | 203 | 🔴 253 | 241 | 216 | 195 |

## crypto

Workloads: hash: SHA-256 and BLAKE2b of 64 MB, four times; password: Argon2id (t=2, 64 MB) of 8 passwords, each checked twice; sign: Ed25519 sign and two verifies of 20,000 messages; encrypt: XChaCha20-Poly1305 of 64 MB in pieces of 1 MB and back. Fledge and C call libsodium; Rust uses the RustCrypto crates (sha2 uses the SHA instructions of ARM, which libsodium does not); Python hashlib; PHP its sodium extension; Node and Ruby OpenSSL. A language without a usual library for a workload (Python, Node and Ruby for Argon2, Lua for all of them) has no value there.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: crypto-time unit=" s" title="crypto: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 9; median of 5 runs" -->
![crypto: Compiled: run time, seconds](../charts/crypto-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| encrypt | 🟢 **0.254** | 🟢 **0.252** | 🔴 0.263 | 🟢 **0.25** |
| hash | 🟢 **0.341** | 🟢 **0.341** | 0.788 | 🔴 0.899 |
| password | 🔴 1.25 | 🔴 1.26 | 🟢 **1.18** | 🔴 1.25 |
| sign | 🔴 1.62 | 🔴 1.62 | 🟢 **1.24** | 🔴 1.62 |

### Interpreters: run time, seconds

<!-- chart: crypto-interp-time unit=" s" title="crypto: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 9; median of 5 runs" -->
![crypto: Interpreters: run time, seconds](../charts/crypto-interp-time.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| encrypt | 🟢 **0.257** | 🟢 **0.259** | – | 🔴 0.318 | – | – |
| hash | 🟢 **0.345** | 🟢 **0.346** | 0.385 | 🔴 1.13 | – | – |
| password | 🟢 **1.26** | 🟢 **1.25** | – | 🔴 1.32 | – | – |
| sign | 🟢 **1.63** | 🟢 **1.62** | – | 🟢 **1.66** | 🔴 3.69 | 🔴 3.63 |

### Compiled: peak memory, MB

<!-- chart: crypto-memory unit=" MB" title="crypto: Compiled: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 9; median of 5 runs" -->
![crypto: Compiled: peak memory, MB](../charts/crypto-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| encrypt | 🟢 **68.5** | 🟢 **68.5** | 🔴 99.9 | 🟢 **67.4** |
| hash | 65.4 | 65.4 | 65.7 | 65.3 |
| password | 67.4 | 67.1 | 65.8 | 67 |
| sign | 1.44 | 1.44 | 🔴 2.19 | 🟢 **1.38** |

### Interpreters: peak memory, MB

<!-- chart: crypto-interp-memory unit=" MB" title="crypto: Interpreters: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 9; median of 5 runs" -->
![crypto: Interpreters: peak memory, MB](../charts/crypto-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| encrypt | 🟢 **74.7** | 81.8 | – | 🔴 91.5 | – | – |
| hash | 🟢 **71.7** | 78.5 | 76.8 | 🔴 86.5 | – | – |
| password | 🟢 **73.1** | 79.6 | – | 🔴 87.5 | – | – |
| sign | 🟢 **7.61** | 15 | – | 22.2 | 🔴 60.1 | 22.6 |

### Compiled: size of the program, KB

<!-- chart: crypto-size unit=" KB" title="crypto: Compiled: size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 9; median of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![crypto: Compiled: size of the program, KB](../charts/crypto-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| encrypt | 71 | 59 | 🔴 448 | 🟢 **34** |
| hash | 87 | 92 | 🔴 461 | 🟢 **33** |
| password | 53 | 57 | 🔴 501 | 🟢 **33** |
| sign | 53 | 57 | 🔴 519 | 🟢 **33** |

### Compiled: source tokens

<!-- chart: crypto-compiled-tokens unit="" title="crypto: Compiled: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 9; median of 5 runs" -->
![crypto: Compiled: source tokens](../charts/crypto-compiled-tokens.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| encrypt | 🟢 **94** | 223 | 🔴 329 |
| hash | 🟢 **55** | 163 | 🔴 228 |
| password | 🟢 **68** | 213 | 🔴 231 |
| sign | 🟢 **80** | 131 | 🔴 222 |

### Compiled: source lines

<!-- chart: crypto-compiled-lines unit="" title="crypto: Compiled: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 9; median of 5 runs" -->
![crypto: Compiled: source lines](../charts/crypto-compiled-lines.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| encrypt | 🟢 **14** | 19 | 🔴 30 |
| hash | 🟢 **10** | 15 | 🔴 22 |
| password | 🟢 **10** | 16 | 🔴 18 |
| sign | 🟢 **11** | 14 | 🔴 20 |

### Interpreters: source tokens

<!-- chart: crypto-interp-tokens unit="" title="crypto: Interpreters: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 9; median of 5 runs" -->
![crypto: Interpreters: source tokens](../charts/crypto-interp-tokens.svg)

| | fledge | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|
| encrypt | 🟢 **94** | – | 🔴 181 | – | – |
| hash | 🟢 **55** | 65 | 🔴 72 | – | – |
| password | 🟢 **68** | – | 🔴 117 | – | – |
| sign | 80 | – | 🔴 126 | 117 | 🟢 **77** |

### Interpreters: source lines

<!-- chart: crypto-interp-lines unit="" title="crypto: Interpreters: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 9; median of 5 runs" -->
![crypto: Interpreters: source lines](../charts/crypto-interp-lines.svg)

| | fledge | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|
| encrypt | 🔴 14 | – | 🟢 **11** | – | – |
| hash | 🔴 10 | 7 | 🟢 **6** | – | – |
| password | 🔴 10 | – | 🟢 **7** | – | – |
| sign | 🔴 11 | – | 10 | 🟢 **9** | 🟢 **9** |

## zip

Workloads: compress: gzip (level 6) of a 32 MB web server log and back; decompress: a .gz of that log, then count the lines with status 404; archive: 2,000 files of 4 KB into a zip archive and all read back. Fledge and C call zlib and libzip; Rust uses flate2 (miniz_oxide) and the zip crate; Python gzip and zipfile; PHP zlib and ZipArchive; Node and Ruby zlib (they have no zip archives without packages). Lua has no zlib without packages.

ASM: `fledge --release no-asm` is the same program with `FLEDGE_NO_ASM=1`, so without the hand-written vector code (NEON here; SSE2/AVX2 on x86-64; src/runtime.c "simd"). decompress gains from it: `split` finds `" 404 "` with a vector memmem (first and last byte compared at 32 places at once) instead of the C library's memmem, 0.060 -> 0.032 s.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: zip-time unit=" s" title="zip: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![zip: Compiled: run time, seconds](../charts/zip-time.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| archive | 0.115 | 🔴 0.119 | 🔴 0.116 | 🔴 0.119 | 🟢 **0.109** |
| compress | 🟢 **0.329** | 🟢 **0.332** | 🟢 **0.329** | 🔴 0.356 | 🟢 **0.333** |
| decompress | 🟢 **0.0239** | 0.0488 | 🟢 **0.0239** | 🔴 0.0645 | 0.0388 |

### Interpreters: run time, seconds

<!-- chart: zip-interp-time unit=" s" title="zip: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![zip: Interpreters: run time, seconds](../charts/zip-interp-time.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| archive | 🟢 **0.122** | 🟢 **0.124** | 0.149 | 🔴 0.16 | – | – |
| compress | 🟢 **0.335** | 🟢 **0.338** | 0.354 | 🔴 0.409 | 0.384 | 0.384 |
| decompress | 🟢 **0.0312** | 🟢 **0.0316** | 0.063 | 0.0869 | 0.0915 | 🔴 0.0977 |

### Compiled: peak memory, MB

<!-- chart: zip-memory unit=" MB" title="zip: Compiled: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![zip: Compiled: peak memory, MB](../charts/zip-memory.svg)

| | fledge --release | fledge --release no-asm | fledge | rust | c |
|---|---:|---:|---:|---:|---:|
| archive | 🔴 63.8 | 🔴 64.2 | 🔴 63.9 | 42.2 | 🟢 **14.8** |
| compress | 🟢 **69.9** | 🟢 **69.9** | 🟢 **69.9** | 🔴 78.5 | 🟢 **69.5** |
| decompress | 🔴 70 | 🔴 70.1 | 🔴 70 | 🟢 **54** | 🟢 **53.4** |

### Interpreters: peak memory, MB

<!-- chart: zip-interp-memory unit=" MB" title="zip: Interpreters: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![zip: Interpreters: peak memory, MB](../charts/zip-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| archive | 71.3 | 🔴 78.5 | 🟢 **54** | 75.5 | – | – |
| compress | 🟢 **77.3** | 86.2 | 97.1 | 123 | 🔴 148 | 124 |
| decompress | 77.5 | 86.4 | 🟢 **64.8** | 90.4 | 🔴 148 | 🟢 **65.8** |

### Compiled: size of the program, KB

<!-- chart: zip-size unit=" KB" title="zip: Compiled: size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![zip: Compiled: size of the program, KB](../charts/zip-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| archive | 120 | 112 | 🔴 775 | 🟢 **34** |
| compress | 104 | 95 | 🔴 535 | 🟢 **34** |
| decompress | 103 | 111 | 🔴 498 | 🟢 **33** |

### Compiled: source tokens

<!-- chart: zip-compiled-tokens unit="" title="zip: Compiled: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![zip: Compiled: source tokens](../charts/zip-compiled-tokens.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| archive | 🟢 **123** | 264 | 🔴 395 |
| compress | 🟢 **37** | 146 | 🔴 403 |
| decompress | 🟢 **37** | 103 | 🔴 353 |

### Compiled: source lines

<!-- chart: zip-compiled-lines unit="" title="zip: Compiled: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![zip: Compiled: source lines](../charts/zip-compiled-lines.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| archive | 🟢 **15** | 23 | 🔴 37 |
| compress | 🟢 **5** | 12 | 🔴 37 |
| decompress | 🟢 **4** | 9 | 🔴 36 |

### Interpreters: source tokens

<!-- chart: zip-interp-tokens unit="" title="zip: Interpreters: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![zip: Interpreters: source tokens](../charts/zip-interp-tokens.svg)

| | fledge | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|
| archive | 🟢 **123** | 136 | 🔴 171 | – | – |
| compress | 🟢 **37** | 52 | 53 | 🔴 76 | 55 |
| decompress | 🟢 **37** | 40 | 🟢 **38** | 🔴 66 | 39 |

### Interpreters: source lines

<!-- chart: zip-interp-lines unit="" title="zip: Interpreters: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![zip: Interpreters: source lines](../charts/zip-interp-lines.svg)

| | fledge | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|
| archive | 🔴 15 | 🟢 **13** | 🟢 **13** | – | – |
| compress | 🔴 5 | 🔴 5 | 🟢 **3** | 🔴 5 | 🔴 5 |
| decompress | 🔴 4 | 🔴 4 | 🟢 **2** | 🔴 4 | 🔴 4 |

## sqlite

Workloads: insert: 200,000 inserts with parameters in one transaction into a new file; query: all 200,000 rows of a table read five times; lookup: 100,000 rows read by primary key. Fledge, C and Rust (rusqlite) use SQLite 3.54 of Homebrew; Python, PHP and Node (node:sqlite) the SQLite built into them. Lua and Ruby have no SQLite without packages. Fledge's `sqlite.rows` gives all rows of a query at once, as `[[sqlite.Value]]`, so query keeps 200,000 rows in memory (140 MB) where C and Rust read one row at a time. C# uses Microsoft.Data.Sqlite 10.0 with its bundled SQLite (e_sqlite3; the 1.5 MB library is not in the size, as the system SQLite of C and Rust is not); Java and Kotlin JDBC with xerial sqlite-jdbc 3.51 (its own SQLite, the jar not in the size; Kotlin's jar holds the Kotlin library); Go database/sql with mattn/go-sqlite3 1.14 (cgo, SQLite compiled in); Swift the SQLite3 C API of the macOS SDK (the system SQLite); Zig the C API of Homebrew's SQLite (`zig translate-c`), binding the name with SQLITE_STATIC because translate-c cannot express SQLITE_TRANSIENT.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: sqlite-time unit=" s" title="sqlite: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![sqlite: Compiled: run time, seconds](../charts/sqlite-time.svg)

| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| insert | 0.0688 | 0.0718 | 0.0709 | 0.073 | 0.291 | 0.144 | 🔴 0.777 | 🔴 0.779 | 0.143 | 0.0916 | 🟢 **0.0663** |
| lookup | 🟢 **0.444** | 🟢 **0.448** | 🟢 **0.443** | 🟢 **0.445** | 0.561 | 0.484 | 🔴 0.87 | 🔴 0.877 | 0.56 | 0.506 | 🟢 **0.443** |
| query | 0.109 | 0.129 | 0.119 | 0.0971 | 0.368 | 0.246 | 🔴 0.743 | 🔴 0.747 | 0.533 | 🟢 **0.0664** | 0.1 |

### Interpreters: run time, seconds

<!-- chart: sqlite-interp-time unit=" s" title="sqlite: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![sqlite: Interpreters: run time, seconds](../charts/sqlite-interp-time.svg)

| | fledge interp | fledge run | python | php | node |
|---|---:|---:|---:|---:|---:|
| insert | 🔴 0.214 | 🟢 **0.0913** | 0.19 | 0.154 | 0.13 |
| lookup | 0.558 | 🟢 **0.464** | 0.536 | 🔴 0.865 | 0.503 |
| query | 🔴 0.598 | 🟢 **0.187** | 🔴 0.607 | 0.27 | 0.526 |

### Compiled: peak memory, MB

<!-- chart: sqlite-memory unit=" MB" title="sqlite: Compiled: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![sqlite: Compiled: peak memory, MB](../charts/sqlite-memory.svg)

| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| insert | 🟢 **4.78** | 4.88 | 5.2 | 🟢 **4.67** | 63.9 | 19.2 | 🔴 288 | 🔴 289 | 15.6 | 9.67 | 5.05 |
| lookup | 4.5 | 🟢 **4.33** | 4.59 | 🟢 **4.36** | 60 | 18.9 | 🔴 114 | 🔴 117 | 14.8 | 8.19 | 4.69 |
| query | 4.48 | 4.55 | 4.92 | 🟢 **4.31** | 60.9 | 17.2 | 🔴 201 | 🔴 202 | 15.7 | 8.2 | 4.64 |

### Interpreters: peak memory, MB

<!-- chart: sqlite-interp-memory unit=" MB" title="sqlite: Interpreters: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![sqlite: Interpreters: peak memory, MB](../charts/sqlite-interp-memory.svg)

| | fledge interp | fledge run | python | php | node |
|---|---:|---:|---:|---:|---:|
| insert | 🟢 **12.1** | 19.7 | 14.8 | 25.8 | 🔴 45.2 |
| lookup | 🟢 **11.6** | 19.6 | 14.4 | 25.5 | 🔴 43.4 |
| query | 🟢 **11.7** | 19.8 | 14.4 | 25.4 | 🔴 44.2 |

### Compiled: size of the program, KB

<!-- chart: sqlite-size unit=" KB" title="sqlite: Compiled: size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![sqlite: Compiled: size of the program, KB](../charts/sqlite-size.svg)

| | fledge --release | fledge | rust | c | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| insert | 122 | 95 | 473 | 34 | 271 | 2861 | 🟢 **2** | 5744 | 🔴 6787 | 53 | 518 |
| lookup | 106 | 94 | 471 | 33 | 270 | 2845 | 🟢 **2** | 5743 | 🔴 6734 | 51 | 517 |
| query | 106 | 95 | 474 | 33 | 270 | 2845 | 🟢 **2** | 5743 | 🔴 6717 | 52 | 517 |

### Compiled: source tokens

<!-- chart: sqlite-compiled-tokens unit="" title="sqlite: Compiled: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![sqlite: Compiled: source tokens](../charts/sqlite-compiled-tokens.svg)

| | fledge | rust | c | C# | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| insert | 🟢 **158** | 227 | 387 | 293 | 271 | 249 | 296 | 335 | 🔴 562 |
| lookup | 🟢 **87** | 132 | 209 | 143 | 156 | 142 | 183 | 169 | 🔴 339 |
| query | 🟢 **136** | 213 | 240 | 175 | 188 | 166 | 235 | 197 | 🔴 361 |

### Compiled: source lines

<!-- chart: sqlite-compiled-lines unit="" title="sqlite: Compiled: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![sqlite: Compiled: source lines](../charts/sqlite-compiled-lines.svg)

| | fledge | rust | c | C# | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| insert | 🟢 **13** | 18 | 30 | 30 | 28 | 28 | 🔴 42 | 25 | 34 |
| lookup | 🟢 **9** | 12 | 20 | 14 | 18 | 17 | 🔴 29 | 15 | 24 |
| query | 🟢 **17** | 🟢 **17** | 24 | 19 | 20 | 21 | 🔴 36 | 🟢 **17** | 27 |

### Interpreters: source tokens

<!-- chart: sqlite-interp-tokens unit="" title="sqlite: Interpreters: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![sqlite: Interpreters: source tokens](../charts/sqlite-interp-tokens.svg)

| | fledge | python | php | node |
|---|---:|---:|---:|---:|
| insert | 158 | 🟢 **137** | 🔴 202 | 168 |
| lookup | 87 | 🟢 **71** | 🔴 112 | 88 |
| query | 🔴 136 | 🟢 **94** | 🔴 134 | 126 |

### Interpreters: source lines

<!-- chart: sqlite-interp-lines unit="" title="sqlite: Interpreters: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 8; median of 5 runs" -->
![sqlite: Interpreters: source lines](../charts/sqlite-interp-lines.svg)

| | fledge | python | php | node |
|---|---:|---:|---:|---:|
| insert | 13 | 🟢 **10** | 🔴 15 | 🟢 **10** |
| lookup | 🔴 9 | 🟢 **6** | 🔴 9 | 🟢 **6** |
| query | 🔴 17 | 12 | 🟢 **11** | 14 |

## postgres

Workloads against a PostgreSQL 17 server of the benchmark's own on a Unix socket (fsync off): insert: 20,000 inserts with parameters in one transaction; query: all 50,000 rows of a table read four times; lookup: 20,000 rows read by primary key. Fledge and C use libpq, Rust the postgres crate, PHP its pgsql extension; Python, Node, Lua and Ruby have no PostgreSQL driver without packages.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: postgres-time unit=" s" title="postgres: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 10; median of 5 runs" -->
![postgres: Compiled: run time, seconds](../charts/postgres-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| insert | 🟢 **0.308** | 0.335 | 🔴 0.664 | 0.339 |
| lookup | 🟢 **0.313** | 🟢 **0.308** | 🔴 0.65 | 🟢 **0.314** |
| query | 🟢 **0.046** | 🟢 **0.0473** | 🔴 0.0528 | 🔴 0.0534 |

### Interpreters: run time, seconds

<!-- chart: postgres-interp-time unit=" s" title="postgres: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 10; median of 5 runs" -->
![postgres: Interpreters: run time, seconds](../charts/postgres-interp-time.svg)

| | fledge interp | fledge run | php |
|---|---:|---:|---:|
| insert | 🟢 **0.333** | 0.353 | 🔴 0.407 |
| lookup | 0.328 | 🟢 **0.317** | 🔴 0.357 |
| query | 🔴 0.164 | 🟢 **0.0629** | 0.114 |

### Compiled: peak memory, MB

<!-- chart: postgres-memory unit=" MB" title="postgres: Compiled: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 10; median of 5 runs" -->
![postgres: Compiled: peak memory, MB](../charts/postgres-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| insert | 🟢 **4.23** | 🟢 **4.23** | 🔴 4.28 | 🟢 **4.11** |
| lookup | 🔴 4.88 | 🔴 4.83 | 🟢 **4.22** | 4.7 |
| query | 🟢 **4.58** | 4.73 | 🔴 30.1 | 13.7 |

### Interpreters: peak memory, MB

<!-- chart: postgres-interp-memory unit=" MB" title="postgres: Interpreters: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 10; median of 5 runs" -->
![postgres: Interpreters: peak memory, MB](../charts/postgres-interp-memory.svg)

| | fledge interp | fledge run | php |
|---|---:|---:|---:|
| insert | 🟢 **14.2** | 🔴 23.2 | 🔴 23.3 |
| lookup | 🟢 **14.8** | 22.9 | 🔴 23.8 |
| query | 🟢 **15** | 22.9 | 🔴 36.9 |

### Compiled: size of the program, KB

<!-- chart: postgres-size unit=" KB" title="postgres: Compiled: size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 10; median of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![postgres: Compiled: size of the program, KB](../charts/postgres-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| insert | 137 | 111 | 🔴 1456 | 🟢 **34** |
| lookup | 121 | 111 | 🔴 1398 | 🟢 **33** |
| query | 137 | 112 | 🔴 1398 | 🟢 **34** |

### Compiled: source tokens

<!-- chart: postgres-compiled-tokens unit="" title="postgres: Compiled: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 10; median of 5 runs" -->
![postgres: Compiled: source tokens](../charts/postgres-compiled-tokens.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| insert | 🟢 **163** | 235 | 🔴 501 |
| lookup | 🟢 **92** | 161 | 🔴 290 |
| query | 🟢 **139** | 212 | 🔴 331 |

### Compiled: source lines

<!-- chart: postgres-compiled-lines unit="" title="postgres: Compiled: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 10; median of 5 runs" -->
![postgres: Compiled: source lines](../charts/postgres-compiled-lines.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| insert | 🟢 **11** | 15 | 🔴 38 |
| lookup | 🟢 **9** | 14 | 🔴 27 |
| query | 🟢 **17** | 19 | 🔴 30 |

### Interpreters: source tokens

<!-- chart: postgres-interp-tokens unit="" title="postgres: Interpreters: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 10; median of 5 runs" -->
![postgres: Interpreters: source tokens](../charts/postgres-interp-tokens.svg)

| | fledge | php |
|---|---:|---:|
| insert | 🟢 **163** | 🔴 182 |
| lookup | 🟢 **92** | 🔴 99 |
| query | 🟢 **139** | 🔴 150 |

### Interpreters: source lines

<!-- chart: postgres-interp-lines unit="" title="postgres: Interpreters: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 10; median of 5 runs" -->
![postgres: Interpreters: source lines](../charts/postgres-interp-lines.svg)

| | fledge | php |
|---|---:|---:|
| insert | 🔴 11 | 🟢 **8** |
| lookup | 🔴 9 | 🟢 **5** |
| query | 🔴 17 | 🟢 **12** |

## Input and output: json, config, fs, process, log, cli

Each language with its usual library for the task; a dash means none comes with it (no JSON or TOML in Lua, no
folders in Lua, TOML only in Python 3.11+ and Bun, no help text in Node). Python is 3.15, Ruby 4.0, PHP 8.6,
Node 22, Bun 1.4, Lua 5.5, LuaJIT 2.1, rustc 1.99.1. The load average was 18–19 during these runs (other agents
were building), so differences under ~10% mean little.

## json

Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.5; best of 5 runs. 10.5 MB, an array of 32,000 user records (gen.py). parse: into dynamic values, then sums. read: straight into structs (json.read([User], text), serde derive; classes or structs filled from parsed values in the interpreters). write: read into structs, then write compact JSON. Lua has no JSON library. Other compiled languages (bench/langs.py): C# System.Text.Json (JsonDocument for parse; records with a source-generated context for read/write, so the same code runs under NativeAOT); Java Jackson 2.20 (readTree; records); Kotlin Jackson with jackson-module-kotlin (data classes); Go encoding/json (into any; structs); Swift Foundation (JSONSerialization; JSONDecoder/JSONEncoder with Codable, encode(to:) written out so that a missing note is written as null); Zig std.json (Value; parseFromSlice into structs; Stringify), with std.heap.smp_allocator. Times are whole processes, so JVM and .NET start-up and JIT warm-up count. 

### Compiled: run time, seconds

<!-- chart: json-time unit=" s" title="json: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.5; best of 5 runs" -->
![json: run time, compiled](../charts/json-time.svg)

| | fledge --release | fledge | rust | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| parse | 0.0334 | 0.0427 | 0.0695 | 0.0942 | 🟢 **0.0282** | 0.206 | 🔴 0.222 | 0.119 | 0.13 | 0.065 |
| read | 🟢 **0.0236** | 0.0348 | 0.0318 | 0.145 | 0.0628 | 0.238 | 🔴 0.44 | 0.0564 | 0.163 | 0.0342 |
| write | 🟢 **0.029** | 0.0433 | 0.0383 | 0.174 | 0.084 | 0.285 | 🔴 0.483 | 0.0763 | 0.33 | 0.053 |

### Compiled: peak memory, MB

<!-- chart: json-memory unit=" MB" title="json: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.5; best of 5 runs" -->
![json: peak memory, compiled](../charts/json-memory.svg)

| | fledge --release | fledge | rust | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| parse | 58.0 | 58.0 | 67.8 | 61.1 | 🟢 **25.4** | 🔴 193.5 | 🔴 193.6 | 69.1 | 60.2 | 103.8 |
| read | 🟢 **25.3** | 🟢 **25.2** | 26.1 | 77.4 | 42.3 | 141.4 | 🔴 184.9 | 40.6 | 73.0 | 32.0 |
| write | 🟢 **34.1** | 🟢 **34.0** | 🟢 **34.0** | 102.1 | 68.0 | 185.5 | 🔴 204.1 | 58.0 | 126.3 | 45.0 |

### Compiled: size of the program, KB

<!-- chart: json-size unit=" KB" title="json: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.5; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![json: program size](../charts/json-size.svg)

| | fledge --release | fledge | rust | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| parse | 119 | 94 | 485 | 6 | 1385 | 🟢 **1** | 🔴 5743 | 3680 | 54 | 577 |
| read | 169 | 111 | 545 | 31 | 2341 | 🟢 **4** | 🔴 5749 | 3680 | 73 | 597 |
| write | 184 | 112 | 546 | 30 | 2422 | 🟢 **3** | 🔴 5748 | 3680 | 72 | 632 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: json-interp-time unit=" s" title="json: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.5; best of 5 runs" -->
![json: run time, interpreters](../charts/json-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| parse | 🔴 0.232 | 0.063 | 0.0987 | 0.102 | 0.0981 | 🟢 **0.0346** | 0.0916 |
| read | 🔴 0.202 | 0.058 | 0.177 | 0.118 | 0.101 | 🟢 **0.0367** | 0.134 |
| write | 0.25 | 0.0701 | 🔴 0.306 | 0.131 | 0.121 | 🟢 **0.0454** | 0.179 |

### Interpreters: peak memory, MB

<!-- chart: json-interp-memory unit=" MB" title="json: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.5; best of 5 runs" -->
![json: peak memory, interpreters](../charts/json-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| parse | 65.8 | 75.4 | 66.2 | 92.8 | 🔴 100.8 | 🟢 **61.7** | 🟢 **63.6** |
| read | 🟢 **32.2** | 44.7 | 75.6 | 93.3 | 🔴 102.0 | 72.4 | 79.5 |
| write | 🟢 **40.8** | 53.8 | 92.1 | 101.8 | 🔴 108.1 | 88.2 | 🔴 107.6 |

### Size of the source: lines / tokens

| | fledge | rust | C# | Java | Kotlin | Go | Swift | Zig | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| parse | 20 / 152 | 10 / 194 | 12 / 126 | 17 / 171 | 8 / 108 | 26 / 178 | 10 / 106 | 21 / 314 | 4 / 78 | 9 / 102 | 8 / 88 | 3 / 80 |
| read | 21 / 128 | 29 / 254 | 10 / 178 | 16 / 244 | 12 / 186 | 40 / 263 | 20 / 157 | 36 / 368 | 24 / 164 | 22 / 230 | 28 / 222 | 8 / 164 |
| write | 19 / 91 | 25 / 195 | 15 / 183 | 15 / 192 | 13 / 162 | 38 / 246 | 33 / 302 | 31 / 338 | 25 / 178 | 16 / 184 | 23 / 192 | 8 / 158 |

## config

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 17.9; median of 3 runs. toml: 2.5 MB of TOML, 20,000 [[servers]] tables, into structs (config.read, the toml crate with serde, tomllib, Bun.TOML; PHP, Node, Ruby and Lua have no TOML reader). env: a .env file of 200,000 variables (config.parse_env, dotenvy; a 15-line loop in the others, which have no .env reader that returns the values).

### Compiled: run time, seconds

<!-- chart: config-time unit=" s" title="config: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 9.4; best of 5 runs" -->
![config: run time, compiled](../charts/config-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| env | 🟢 **0.106** | 0.122 | 🔴 0.131 |
| toml | 🟢 **0.0408** | 🔴 0.0624 | 0.0546 |

### Compiled: peak memory, MB

<!-- chart: config-memory unit=" MB" title="config: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 9.4; best of 5 runs" -->
![config: peak memory, compiled](../charts/config-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| env | 🔴 653.2 | 🔴 653.3 | 🟢 **36.2** |
| toml | 🟢 **64.1** | 🟢 **64.1** | 🔴 136.8 |

### Compiled: size of the program, KB

<!-- chart: config-size unit=" KB" title="config: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 9.4; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![config: program size](../charts/config-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| env | 🟢 **119** | 127 | 🔴 467 |
| toml | 299 | 🟢 **163** | 🔴 668 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: config-interp-time unit=" s" title="config: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 9.4; best of 5 runs" -->
![config: run time, interpreters](../charts/config-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| env | 0.203 | 0.134 | 0.129 | 0.0948 | 0.135 | 🟢 **0.0595** | 🔴 0.558 | 0.505 | 0.349 |
| toml | 0.359 | 0.0774 | 🔴 0.427 | – | – | 🟢 **0.0457** | – | – | – |

### Interpreters: peak memory, MB

<!-- chart: config-interp-memory unit=" MB" title="config: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 9.4; best of 5 runs" -->
![config: peak memory, interpreters](../charts/config-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| env | 43.6 | 🔴 670.2 | 50.8 | 69.6 | 131.9 | 103.0 | 45.0 | 🟢 **41.3** | 82.2 |
| toml | 72.5 | 83.2 | 🟢 **44.2** | – | – | 🔴 92.0 | – | – | – |

### Size of the source: lines / tokens

| | fledge | rust | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| env | 5 / 65 | 11 / 110 | 15 / 172 | 22 / 251 | 15 / 252 | 16 / 278 | 11 / 176 |
| toml | 23 / 132 | 33 / 275 | 5 / 84 | – | 8 / 88 | – | – |

## fs

Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 8.0; median of 5 runs. A tree of 20,000 files of 0-2,000 bytes in 200 folders. walk: every file and its size (fs.walk_info, walkdir, nftw in C, os.walk, readdirSync recursive, RecursiveDirectoryIterator, Find). copy: copy the tree, count the copies, remove them. Lua has no folder functions.

### Compiled: run time, seconds

<!-- chart: fs-time unit=" s" title="fs: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 8.0; median of 5 runs" -->
![fs: run time, compiled](../charts/fs-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| copy | 🟢 **1.32** | 🟢 **1.31** | 🔴 3.3 | – |
| walk | 🟢 **0.0269** | 🟢 **0.0268** | 🔴 0.0718 | 🟢 **0.027** |

### Compiled: peak memory, MB

<!-- chart: fs-memory unit=" MB" title="fs: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 8.0; median of 5 runs" -->
![fs: peak memory, compiled](../charts/fs-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| copy | 🔴 8.2 | 🔴 8.1 | 🟢 **3.0** | – |
| walk | 🔴 7.3 | 🔴 7.3 | 2.3 | 🟢 **1.7** |

### Compiled: size of the program, KB

<!-- chart: fs-size unit=" KB" title="fs: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 8.0; median of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![fs: program size](../charts/fs-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| copy | 136 | 🟢 **94** | 🔴 488 | – |
| walk | 88 | 92 | 🔴 469 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: fs-interp-time unit=" s" title="fs: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 8.0; median of 5 runs" -->
![fs: run time, interpreters](../charts/fs-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| copy | 1.29 | 1.33 | 🔴 4.36 | 3.35 | 3.92 | 🟢 **1.07** | 3.98 |
| walk | 🟢 **0.0305** | 0.0319 | 0.0974 | 0.121 | 0.126 | 0.086 | 🔴 0.175 |

### Interpreters: peak memory, MB

<!-- chart: fs-interp-memory unit=" MB" title="fs: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 8.0; median of 5 runs" -->
![fs: peak memory, interpreters](../charts/fs-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| copy | 🟢 **14.2** | 20.1 | 14.8 | 27.6 | 🔴 46.8 | 35.8 | 24.5 |
| walk | 13.5 | 20.5 | 🟢 **11.0** | 23.0 | 🔴 55.4 | 34.6 | 17.9 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| copy | 5 / 55 | 17 / 253 | – | 5 / 66 | 22 / 253 | 5 / 101 | 5 / 66 |
| walk | 3 / 52 | 12 / 127 | 19 / 153 | 7 / 68 | 11 / 94 | 11 / 114 | 9 / 63 |

## process

Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 13.3; median of 5 runs. spawn: run echo 1,000 times and keep its output. capture: run cat on a 20 MB file 10 times and keep the output (process.run, std::process::Command, subprocess, spawnSync, proc_open, io.popen, Open3). Starting a process costs about 2 ms on macOS for everyone.

### Compiled: run time, seconds

<!-- chart: process-time unit=" s" title="process: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 13.3; median of 5 runs" -->
![process: run time, compiled](../charts/process-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| capture | 🟢 **0.0941** | 🟢 **0.0967** | 🔴 0.16 |
| spawn | 2.45 | 2.45 | 2.48 |

### Compiled: peak memory, MB

<!-- chart: process-memory unit=" MB" title="process: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 13.3; median of 5 runs" -->
![process: peak memory, compiled](../charts/process-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| capture | 🟢 **51.0** | 🟢 **50.8** | 🔴 89.8 |
| spawn | 🔴 2.8 | 🟢 **2.6** | 2.7 |

### Compiled: size of the program, KB

<!-- chart: process-size unit=" KB" title="process: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 13.3; median of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![process: program size](../charts/process-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| capture | 🟢 **69** | 76 | 🔴 468 |
| spawn | 🟢 **69** | 76 | 🔴 466 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: process-interp-time unit=" s" title="process: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 13.3; median of 5 runs" -->
![process: run time, interpreters](../charts/process-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| capture | 0.0978 | 0.0988 | 0.229 | 0.166 | 0.158 | 🟢 **0.0929** | 0.126 | 0.177 | 🔴 0.37 |
| spawn | 2.49 | 2.6 | 🔴 3.36 | 2.72 | 2.65 | 🟢 **1.72** | 🔴 3.32 | 🔴 3.3 | 2.64 |

### Interpreters: peak memory, MB

<!-- chart: process-interp-memory unit=" MB" title="process: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 13.3; median of 5 runs" -->
![process: peak memory, interpreters](../charts/process-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| capture | 56.5 | 61.8 | 104.0 | 🟢 **49.4** | 🔴 310.8 | 243.1 | 85.4 | 65.1 | 85.6 |
| spawn | 8.3 | 13.3 | 17.6 | 23.0 | 🔴 46.0 | 40.0 | 🟢 **3.0** | 3.3 | 27.2 |

### Size of the source: lines / tokens

| | fledge | rust | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| capture | 6 / 52 | 9 / 108 | 2 / 50 | 13 / 147 | 4 / 78 | 7 / 61 | 2 / 41 |
| spawn | 6 / 47 | 8 / 83 | 2 / 43 | 13 / 144 | 4 / 64 | 7 / 49 | 2 / 40 |

## log

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.3; median of 3 runs. text: 200,000 messages with a field to a file, a quarter below the level. jsonl: 200,000 messages as JSON lines (log; log with simplelog and with a small serde_json logger; logging, error_log, Logger; Node has no logger: a write per line). All write each line at once. simplelog spends most of its time finding the local time zone for each line.

### Compiled: run time, seconds

<!-- chart: log-time unit=" s" title="log: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.7; best of 5 runs" -->
![log: run time, compiled](../charts/log-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| jsonl | 🟢 **0.642** | 🟢 **0.633** | 🔴 1.07 |
| text | 0.458 | 🟢 **0.439** | 🔴 3.57 |

### Compiled: peak memory, MB

<!-- chart: log-memory unit=" MB" title="log: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.7; best of 5 runs" -->
![log: peak memory, compiled](../charts/log-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| jsonl | 🔴 39.9 | 🔴 40.0 | 🟢 **15.7** |
| text | 🔴 20.0 | 🔴 20.0 | 🟢 **7.6** |

### Compiled: size of the program, KB

<!-- chart: log-size unit=" KB" title="log: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.7; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![log: program size](../charts/log-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| jsonl | 🟢 **120** | 128 | 🔴 486 |
| text | 🟢 **120** | 128 | 🔴 487 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: log-interp-time unit=" s" title="log: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.7; best of 5 runs" -->
![log: run time, interpreters](../charts/log-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| jsonl | 0.755 | 🟢 **0.634** | 1.92 | 🔴 5.87 | 0.79 | 🟢 **0.621** | 1.02 |
| text | 0.498 | 🟢 **0.426** | 1.28 | 🔴 4.51 | 0.556 | 0.468 | 0.877 |

### Interpreters: peak memory, MB

<!-- chart: log-interp-memory unit=" MB" title="log: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 11.7; best of 5 runs" -->
![log: peak memory, interpreters](../charts/log-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| jsonl | 44.6 | 53.3 | 🟢 **15.3** | 67.0 | 🔴 125.2 | 75.4 | 18.5 |
| text | 24.8 | 33.4 | 🟢 **15.3** | 44.3 | 🔴 81.2 | 57.6 | 20.0 |

### Size of the source: lines / tokens

| | fledge | rust | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|---:|
| jsonl | 14 / 127 | 25 / 376 | 14 / 177 | 8 / 172 | 8 / 145 | 9 / 140 |
| text | 17 / 142 | 15 / 194 | 11 / 132 | 20 / 228 | 14 / 201 | 13 / 97 |

## cli

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 19.1; median of 3 runs. parse: 100,000 command lines against 8 options (cli.parse_args, clap with derive, argparse, util.parseArgs, OptionParser). help: declare the options and make the --help text, 20,000 times (Node has no help text).

### Compiled: run time, seconds

<!-- chart: cli-time unit=" s" title="cli: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.6; best of 5 runs" -->
![cli: run time, compiled](../charts/cli-time.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| help | 🟢 **0.0219** | 0.0282 | 🔴 0.399 |
| parse | 🟢 **0.0363** | 0.0645 | 🔴 0.982 |

### Compiled: peak memory, MB

<!-- chart: cli-memory unit=" MB" title="cli: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.6; best of 5 runs" -->
![cli: peak memory, compiled](../charts/cli-memory.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| help | 🔴 55.9 | 🔴 55.9 | 🟢 **3.2** |
| parse | 🔴 89.6 | 🔴 89.9 | 🟢 **3.5** |

### Compiled: size of the program, KB

<!-- chart: cli-size unit=" KB" title="cli: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.6; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![cli: program size](../charts/cli-size.svg)

| | fledge --release | fledge | rust |
|---|---:|---:|---:|
| help | 🟢 **103** | 108 | 🔴 629 |
| parse | 🟢 **103** | 109 | 🔴 787 |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: cli-interp-time unit=" s" title="cli: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.6; best of 5 runs" -->
![cli: run time, interpreters](../charts/cli-interp-time.svg)

| | fledge interp | fledge run | python | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|
| help | 0.071 | 🟢 **0.0356** | 🔴 3.56 | – | – | 1.57 |
| parse | 0.151 | 🟢 **0.0731** | 1.24 | 0.302 | 0.162 | 🔴 1.33 |

### Interpreters: peak memory, MB

<!-- chart: cli-interp-memory unit=" MB" title="cli: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 8.6; best of 5 runs" -->
![cli: peak memory, interpreters](../charts/cli-interp-memory.svg)

| | fledge interp | fledge run | python | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|
| help | 🔴 69.5 | 67.1 | 17.5 | – | – | 🟢 **16.3** |
| parse | 🔴 97.4 | 🔴 100.4 | 🟢 **14.0** | 44.8 | 35.9 | 17.0 |

### Size of the source: lines / tokens

| | fledge | rust | python | js | ruby |
|---|---:|---:|---:|---:|---:|
| help | 15 / 222 | 29 / 212 | 14 / 265 | – | 15 / 206 |
| parse | 25 / 399 | 31 / 365 | 18 / 372 | 17 / 314 | 21 / 417 |


## collections

Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.9; best of 5 runs. One workload per structure, keys from the same seeded generator in every language (x = x * 48271 % 2147483647). set: 2M adds, 2M lookups, 500k removes of ints below 1M. deque: 10M push_back, 3.3M push_front, 5M pop_front, 2M pop_back. heap: 2M pushes, a pop after every second, then all popped. sorted_map: 500k sets, 500k gets, 100k removes, 10k ranges of 1000, then all keys in order. counter: 5M ints below 100k, the 5 most common. lru: capacity 50k, 3M gets of keys below 100k, put on a miss. Rust: std HashSet (SipHash), VecDeque, BinaryHeap, BTreeMap, HashMap, and an LRU in Vecs as in Fledge (std has none). C++: unordered_set, deque, priority_queue, map, unordered_map, list + unordered_map. Interpreters: their own structure (Python set, deque, heapq, Counter, OrderedDict; PHP arrays, SplDoublyLinkedList, SplMinHeap; JS Set, Map; Lua tables; Ruby Set, Array, Hash); none of them has a sorted map, and JS, Lua have no deque or heap. JS has no LRU: the Map idiom (delete, set, keys().next()) took 24 s in Node and was left out. Other compiled languages (bench/langs.py): C# HashSet, LinkedList (.NET has no deque), PriorityQueue, SortedSet of (key, value) by key (SortedDictionary has no range search; GetViewBetween), Dictionary, LinkedList + Dictionary LRU. Java HashSet, ArrayDeque, PriorityQueue, TreeMap, HashMap, LinkedHashMap in access order; Kotlin the same through its own HashSet, ArrayDeque, HashMap and java.util for the rest (boxed Integers). Go map, container/list (no array deque in the standard library), container/heap, github.com/google/btree (no sorted map in the standard library), map + slices.Sort, container/list + map LRU. Swift Set, Dictionary, Deque and Heap from Apple's swift-collections (none in the standard library), no sorted map (neither has one: left out), LRU in arrays as in Rust. Zig std.AutoHashMap, std.Deque, std.PriorityQueue, LRU in arrays with an array hash map (std.AutoHashMap keeps a tombstone per removed key and took 11 s); no sorted map (std.Treap has no lower-bound search: left out). Zig uses std.heap.smp_allocator. Times are whole processes, so JVM and .NET start-up and JIT warm-up count.

### Compiled: run time, seconds

<!-- chart: collections-time unit=" s" title="collections: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.9; best of 5 runs" -->
![collections: run time, compiled](../charts/collections-time.svg)

| | fledge --release | fledge | rust | c++ | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| counter | 🟢 **0.0581** | 0.0864 | 0.0797 | 0.0611 | 0.173 | 0.102 | 0.355 | 🔴 0.495 | 0.0792 | 0.206 | 0.112 |
| deque | 0.0796 | 0.11 | 🟢 **0.0397** | 0.0554 | 🔴 1.28 | 🔴 1.25 | 0.252 | 0.37 | 0.936 | 0.203 | 0.0808 |
| heap | 0.158 | 0.23 | 🟢 **0.153** | 0.215 | 0.561 | 0.319 | 🔴 0.986 | 🔴 1 | 0.623 | 0.192 | 0.242 |
| lru | 🟢 **0.0805** | 0.1 | 0.12 | 🔴 0.36 | 0.216 | 0.205 | 0.181 | 0.182 | 0.239 | 0.198 | 0.173 |
| set | 🟢 **0.0612** | 0.086 | 0.0814 | 0.247 | 0.0919 | 0.0685 | 0.268 | 🔴 0.28 | 0.124 | 0.116 | 0.0887 |
| sorted_map | 🟢 **0.108** | 0.127 | 0.13 | 0.324 | 🔴 0.836 | 0.654 | 0.714 | 0.723 | 0.21 | – | – |

### Compiled: peak memory, MB

<!-- chart: collections-memory unit=" MB" title="collections: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.9; best of 5 runs" -->
![collections: peak memory, compiled](../charts/collections-memory.svg)

| | fledge --release | fledge | rust | c++ | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| counter | 7.8 | 7.8 | 4.2 | 6.8 | 44.2 | 11.0 | 115.5 | 🔴 160.9 | 6.9 | 6.3 | 🟢 **3.8** |
| deque | 65.2 | 65.2 | 38.4 | 🟢 **25.8** | 380.7 | 342.6 | 326.7 | 330.5 | 🔴 457.9 | 88.0 | 55.5 |
| heap | 5.6 | 5.6 | 🟢 **5.3** | 9.1 | 52.2 | 19.8 | 🔴 88.0 | 🔴 89.8 | 19.0 | 9.5 | 8.5 |
| lru | 6.2 | 6.2 | 7.0 | 21.3 | 57.5 | 26.8 | 🔴 143.3 | 🔴 144.8 | 18.3 | 6.1 | 🟢 **4.9** |
| set | 17.2 | 17.2 | 🟢 **11.5** | 53.6 | 69.2 | 37.1 | 🔴 159.2 | 🔴 158.6 | 18.0 | 18.2 | 16.6 |
| sorted_map | 21.2 | 21.3 | 🟢 **8.7** | 22.1 | 66.5 | 31.3 | 🔴 81.8 | 🔴 82.6 | 12.2 | – | – |

### Compiled: size of the program, KB

<!-- chart: collections-size unit=" KB" title="collections: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.9; best of 5 runs; Fledge sizes: 21 December 2026, bench/sizes.py" -->
![collections: program size](../charts/collections-size.svg)

| | fledge --release | fledge | rust | c++ | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| counter | 87 | 74 | 444 | 35 | 6 | 1499 | 🟢 **1** | 🔴 5743 | 2358 | 56 | 535 |
| deque | 51 | 56 | 426 | 34 | 5 | 1207 | 🟢 **1** | 🔴 5742 | 2357 | 438 | 517 |
| heap | 51 | 56 | 426 | 34 | 5 | 1207 | 🟢 **1** | 🔴 5743 | 2358 | 229 | 517 |
| lru | 53 | 56 | 443 | 35 | 6 | 1207 | 🟢 **2** | 🔴 5744 | 2357 | 56 | 538 |
| set | 51 | 55 | 426 | 34 | 5 | 1207 | 🟢 **1** | 🔴 5743 | 2357 | 52 | 517 |
| sorted_map | 70 | 56 | 442 | 33 | 6 | 1223 | 🟢 **2** | 🔴 5743 | 2393 | – | – |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: collections-interp-time unit=" s" title="collections: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.9; best of 5 runs" -->
![collections: run time, interpreters](../charts/collections-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| counter | 0.498 | 🟢 **0.125** | 🔴 2.69 | 0.452 | 1.03 | 0.492 | 0.259 | 🟢 **0.122** | 0.96 |
| deque | 1.05 | 🟢 **0.0909** | 🔴 2.69 | 0.89 | – | – | – | – | 1.57 |
| heap | 1.6 | 🟢 **0.275** | 🔴 3.36 | 1.16 | – | – | – | – | – |
| lru | 0.918 | 🟢 **0.11** | 1.29 | 🔴 2.09 | – | – | – | – | 0.585 |
| set | 0.347 | 🟢 **0.0882** | 🔴 1.45 | 0.243 | 0.685 | 0.372 | 0.167 | 🟢 **0.0885** | 0.756 |
| sorted_map | 🔴 0.516 | 🟢 **0.136** | – | – | – | – | – | – | – |

### Interpreters: peak memory, MB

<!-- chart: collections-interp-memory unit=" MB" title="collections: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-21, load 12.9; best of 5 runs" -->
![collections: peak memory, interpreters](../charts/collections-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| counter | 14.6 | 16.9 | 24.4 | 30.9 | 🔴 46.2 | 🔴 45.9 | 8.6 | 🟢 **3.8** | 22.8 |
| deque | 126.0 | 🟢 **74.0** | 🔴 255.9 | 216.2 | – | – | – | – | 🟢 **72.5** |
| heap | 20.2 | 🟢 **15.6** | 🔴 58.5 | 39.3 | – | – | – | – | – |
| lru | 25.4 | 🟢 **15.5** | 🔴 71.9 | 27.1 | – | – | – | – | 22.5 |
| set | 24.2 | 26.2 | 99.4 | 60.5 | 77.3 | 🔴 106.6 | 34.3 | 🟢 **15.8** | 59.8 |
| sorted_map | 🟢 **29.1** | 🔴 31.2 | – | – | – | – | – | – | – |

### Size of the source: lines / tokens

| | fledge | rust | c++ | C# | Java | Kotlin | Go | Swift | Zig | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| counter | 12 / 88 | 16 / 174 | 19 / 199 | 11 / 130 | 17 / 193 | 11 / 101 | 20 / 147 | 8 / 101 | 24 / 346 | 7 / 74 | 11 / 118 | 9 / 123 | 11 / 158 | 7 / 57 |
| deque | 16 / 103 | 18 / 141 | 13 / 159 | 18 / 140 | 20 / 162 | 11 / 105 | 26 / 164 | 10 / 106 | 18 / 253 | 12 / 90 | 10 / 147 | – | – | 9 / 84 |
| heap | 22 / 129 | 24 / 192 | 23 / 206 | 18 / 159 | 21 / 166 | 20 / 133 | 37 / 309 | 17 / 123 | 27 / 301 | 18 / 103 | 18 / 168 | – | – | – |
| lru | 14 / 100 | 75 / 683 | 28 / 244 | 24 / 194 | 22 / 178 | 14 / 135 | 29 / 188 | 66 / 453 | 79 / 856 | 16 / 90 | 19 / 166 | – | – | 16 / 88 |
| set | 19 / 132 | 21 / 173 | 20 / 176 | 19 / 167 | 21 / 191 | 18 / 127 | 22 / 164 | 16 / 124 | 24 / 302 | 15 / 100 | 17 / 166 | 16 / 140 | 17 / 145 | 17 / 98 |
| sorted_map | 33 / 237 | 33 / 314 | 30 / 330 | 38 / 363 | 36 / 328 | 35 / 237 | 42 / 340 | – | – | – | – | – | – | – |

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

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load about 30 (other agents); best of 5 runs (`bench.py 5 --min`), after all merges.

### Compiled: run time, seconds

<!-- chart: points-run-time unit=" s" title="points: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.8" -->
![points: run time, compiled](../charts/points-run-time.svg)

| | fledge --release | fledge | c | c++ | rust |
|---|---:|---:|---:|---:|---:|
| 1000k points x 50 | 0.0921 | 🔴 0.381 | 0.0835 | 0.083 | 🟢 **0.0773** |

### Compiled: peak memory, MB

<!-- chart: points-memory unit=" MB" title="points: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 31.8" -->
![points: peak memory, compiled](../charts/points-memory.svg)

| | fledge --release | fledge | c | c++ | rust |
|---|---:|---:|---:|---:|---:|
| points | 🔴 34.3 | 🔴 34.3 | 🟢 **31.7** | 🟢 **31.7** | 🟢 **31.9** |

### Interpreters: run time, seconds

100k points, 10 steps.

<!-- chart: points-interp-run-time unit=" s" title="points: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 30.0" -->
![points: run time, interpreters](../charts/points-interp-run-time.svg)

| | fledge interp | fledge run | python | node | bun | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|
| 100k points x 10 | 0.0856 | 🟢 **0.0142** | 1.11 | 0.124 | 0.073 | 🔴 1.33 | 0.0708 |

### Interpreters: peak memory, MB

<!-- chart: points-interp-memory unit=" MB" title="points: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 30.0" -->
![points: peak memory, interpreters](../charts/points-interp-memory.svg)

| | fledge interp | fledge run | python | node | bun | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|
| 100k points x 10 | 100.0 | 🟢 **11.6** | 32.5 | 🔴 143.9 | 69.9 | 58.1 | 63.1 |
