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

## math, random, encoding, time, unicode

Each of these five has two kinds of tables: compiled (Fledge `build --release`, Fledge `build`, Rust with the crates
named, C where natural) and interpreters (`fledge run --interpret`, `fledge run` with its JIT as a reference,
Python 3.10, PHP 8.6, Node 22, Bun 1.4, Lua 5.5, LuaJIT 2.1, Ruby 4.0), each with the usual library for the task.
A language without what a task needs has no version there (–). Median of 3 runs after one unmeasured run, only 3 because
the load average was about 20 (other agents on the machine). Tokens here are rough: words, numbers and other characters.

## math

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 22.8; median of 3 runs. 5 million points through sin, cos, tan, atan2, hypot, asin (trig), and pow, exp, the logarithms and rounding (explog). All compiled versions call libm; Node and Bun have their own sin and cos.

### Compiled: run time, seconds

<!-- chart: math-time unit=" s" title="math: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 22.8; median of 3 runs" -->
![math: run time, compiled](../charts/math-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| explog | 🔴 0.0998 | 0.0966 | 🟢 **0.0866** | 0.0911 |
| trig | 🔴 0.142 | 🔴 0.141 | 🟢 **0.0943** | 🟢 **0.0958** |

### Compiled: peak memory, MB

<!-- chart: math-memory unit=" MB" title="math: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 22.8; median of 3 runs" -->
![math: peak memory, compiled](../charts/math-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| explog | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |
| trig | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |

### Compiled: size of the program, KB

<!-- chart: math-size unit=" KB" title="math: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 22.8; median of 3 runs" -->
![math: program size](../charts/math-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| explog | 🟢 **34** | 127 | 🔴 425 | 🟢 **33** |
| trig | 🟢 **34** | 127 | 🔴 425 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: math-interp-time unit=" s" title="math: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 22.8; median of 3 runs" -->
![math: run time, interpreters](../charts/math-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| explog | 1.37 | 0.101 | 🔴 2.71 | 0.595 | 0.355 | 0.11 | 0.882 | 🟢 **0.0751** | 1.45 |
| trig | 1.52 | 0.146 | 🔴 2.16 | 0.507 | 0.298 | 0.142 | 0.768 | 🟢 **0.103** | 1.31 |

### Interpreters: peak memory, MB

<!-- chart: math-interp-memory unit=" MB" title="math: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 22.8; median of 3 runs" -->
![math: peak memory, interpreters](../charts/math-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| explog | 3.9 | 6.4 | 9.2 | 23.0 | 🔴 39.1 | 25.1 | 🟢 **1.5** | 1.7 | 16.4 |
| trig | 3.9 | 6.4 | 9.6 | 23.0 | 🔴 40.0 | 24.5 | 🟢 **1.5** | 1.6 | 15.4 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| explog | 9 / 122 | 8 / 133 | 11 / 138 | 8 / 141 | 7 / 129 | 7 / 161 | 10 / 154 | 7 / 107 |
| trig | 9 / 109 | 8 / 112 | 11 / 127 | 6 / 97 | 7 / 113 | 6 / 113 | 9 / 135 | 7 / 99 |

## random

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0; median of 3 runs. 50 million random.int(1, 100) (ints) and random.float() (floats); five shuffles of 10 million ints and a million picks (shuffle). Fledge and C: xoshiro256**; Rust: rand 0.9 SmallRng; the others their own generator. They print means, so the sequences need not agree.

### Compiled: run time, seconds

<!-- chart: random-time unit=" s" title="random: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0; median of 3 runs" -->
![random: run time, compiled](../charts/random-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| floats | 0.0564 | 🔴 0.122 | 🟢 **0.0518** | 0.0615 |
| ints | 0.139 | 🔴 0.148 | 🔴 0.15 | 🟢 **0.0605** |
| shuffle | 0.303 | 🔴 0.597 | 0.474 | 🟢 **0.204** |

### Compiled: peak memory, MB

<!-- chart: random-memory unit=" MB" title="random: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0; median of 3 runs" -->
![random: peak memory, compiled](../charts/random-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| floats | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |
| ints | 🟢 **1.2** | 🟢 **1.2** | 🔴 1.4 | 🟢 **1.2** |
| shuffle | 39.4 | 39.5 | 39.6 | 39.3 |

### Compiled: size of the program, KB

<!-- chart: random-size unit=" KB" title="random: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0; median of 3 runs" -->
![random: program size](../charts/random-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| floats | 🟢 **34** | 127 | 🔴 425 | 🟢 **33** |
| ints | 🟢 **34** | 127 | 🔴 425 | 🟢 **33** |
| shuffle | 51 | 127 | 🔴 425 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: random-interp-time unit=" s" title="random: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0; median of 3 runs" -->
![random: run time, interpreters](../charts/random-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| floats | 0.599 | 0.145 | 🔴 3.19 | 0.975 | 0.329 | 🟢 **0.0563** | 1.07 | 0.264 | 🔴 3.2 |
| ints | 2.16 | 0.165 | 🔴 19.3 | 1.03 | 0.333 | 🟢 **0.0785** | 1.46 | 0.27 | 6.64 |
| shuffle | 0.611 | 0.496 | 🔴 23.3 | 1.4 | 1.38 | 🟢 **0.448** | 5.79 | 0.721 | 2.51 |

### Interpreters: peak memory, MB

<!-- chart: random-interp-memory unit=" MB" title="random: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 18.0; median of 3 runs" -->
![random: peak memory, interpreters](../charts/random-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| floats | 3.1 | 4.5 | 9.7 | 22.9 | 🔴 39.0 | 24.1 | 🟢 **1.5** | 1.7 | 15.9 |
| ints | 3.8 | 4.5 | 9.6 | 22.8 | 🔴 39.3 | 24.3 | 🟢 **1.5** | 1.6 | 15.0 |
| shuffle | 🟢 **42.0** | 🟢 **42.8** | 🔴 392.5 | 175.5 | 117.0 | 185.9 | 238.1 | 129.7 | 129.6 |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| floats | 10 / 62 | 11 / 102 | 26 / 333 | 7 / 50 | 8 / 79 | 6 / 60 | 7 / 73 | 6 / 60 |
| ints | 10 / 59 | 11 / 100 | 34 / 410 | 7 / 50 | 8 / 74 | 6 / 67 | 7 / 77 | 6 / 63 |
| shuffle | 14 / 77 | 16 / 170 | 46 / 562 | 10 / 74 | 11 / 111 | 17 / 183 | 15 / 170 | 8 / 82 |

## encoding

Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23.4; median of 3 runs. Base64 and hex of 32 MB and back (Rust: crates base64 0.22, hex 0.4); 4 million u32 and f64 to bytes and back (numbers). Lua has neither base64 nor hex; LuaJIT has no string.pack.

### Compiled: run time, seconds

<!-- chart: encoding-time unit=" s" title="encoding: run time, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23.4; median of 3 runs" -->
![encoding: run time, compiled](../charts/encoding-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| base64 | 0.0862 | 🔴 0.0904 | 🟢 **0.0387** | 0.0446 |
| hex | 0.105 | 0.106 | 🔴 0.43 | 🟢 **0.0696** |
| numbers | 0.265 | 🔴 0.342 | 🟢 **0.0185** | 0.0191 |

### Compiled: peak memory, MB

<!-- chart: encoding-memory unit=" MB" title="encoding: peak memory, compiled" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23.4; median of 3 runs" -->
![encoding: peak memory, compiled](../charts/encoding-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| base64 | 🔴 287.5 | 🔴 287.6 | 🟢 **108.1** | 🟢 **107.9** |
| hex | 🔴 351.6 | 🔴 351.6 | 137.6 | 🟢 **129.2** |
| numbers | 🔴 292.9 | 🔴 293.0 | 63.3 | 🟢 **47.0** |

### Compiled: size of the program, KB

<!-- chart: encoding-size unit=" KB" title="encoding: program size" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23.4; median of 3 runs" -->
![encoding: program size](../charts/encoding-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| base64 | 69 | 144 | 🔴 446 | 🟢 **33** |
| hex | 69 | 144 | 🔴 445 | 🟢 **33** |
| numbers | 52 | 144 | 🔴 425 | 🟢 **33** |

### Interpreters: run time, seconds (fledge run includes compiling to machine code)

<!-- chart: encoding-interp-time unit=" s" title="encoding: run time, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23.4; median of 3 runs" -->
![encoding: run time, interpreters](../charts/encoding-interp-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| base64 | 0.0959 | 0.0811 | 🔴 0.138 | 0.0897 | 0.0973 | 🟢 **0.0315** | – | 0.0958 |
| hex | 0.113 | 0.102 | 0.0783 | 0.133 | 0.112 | 🟢 **0.0323** | – | 🔴 0.348 |
| numbers | 🔴 3.44 | 0.336 | 2.32 | 0.706 | 0.127 | 🟢 **0.0301** | 2.16 | 1.48 |

### Interpreters: peak memory, MB

<!-- chart: encoding-interp-memory unit=" MB" title="encoding: peak memory, interpreters" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23.4; median of 3 runs" -->
![encoding: peak memory, interpreters](../charts/encoding-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| base64 | 🔴 290.3 | 🔴 293.5 | 🟢 **116.3** | 129.8 | 141.8 | 129.4 | – | 131.6 |
| hex | 🔴 354.2 | 🔴 358.0 | 🟢 **137.1** | 151.0 | 162.0 | 150.8 | – | 160.0 |
| numbers | 296.1 | 299.1 | 🔴 1111.0 | 374.9 | 87.7 | 71.3 | 344.8 | 🟢 **61.5** |

### Size of the source: lines / tokens

| | fledge | rust | c | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| base64 | 8 / 63 | 10 / 131 | 56 / 869 | 6 / 68 | 5 / 75 | 5 / 79 | – | 6 / 70 |
| hex | 8 / 63 | 8 / 115 | 31 / 415 | 6 / 65 | 5 / 73 | 5 / 79 | – | 6 / 72 |
| numbers | 19 / 132 | 18 / 206 | 29 / 351 | 16 / 150 | 15 / 195 | 13 / 158 | 16 / 167 | 12 / 137 |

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

