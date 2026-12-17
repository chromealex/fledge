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

These five run through bench/modules/workloads.py (`bench/run.py --modules math [runs]`): Fledge `build --release`,
Rust with the crates named below, C (`clang -O3`) where natural, Python 3 for reference; all must print the same.
Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, Python 3.10, 2026-12-18, load about 15 (other agents);
median of 5 runs after one unmeasured run. Tokens: o200k, without comments and blank lines.

What each workload does, and where the comparison is not like for like:

- math: 5 million points through sin, cos, tan, atan2, hypot, asin (trig), and pow, exp, the logarithms and
  rounding (explog). All languages call the same libm.
- random: 50 million `random.int(1, 100)` (ints) and `random.float()` (floats); five shuffles of 10 million ints
  and a million picks (shuffle). Fledge and C use xoshiro256\*\*, Rust the crate rand 0.9 with SmallRng
  (xoshiro256++), Python the Mersenne Twister. Fledge pays about 2 ns per call for its loop, which frees the
  memory of every round when it calls a function it cannot see into.
- encoding: base64 and hex of 32 MB and back (crates base64 0.22 and hex 0.4); 4 million u32 and f64 to bytes
  and back (numbers). Fledge writes the numbers with `encoding.u32_le` into a str, one small text per number.
- time: a million times formatted (format) and parsed with offsets (parse); 10 million readings of each clock
  (now). Rust uses chrono 0.4; C uses strftime, strptime and timegm of the system, which are slow on macOS.
- unicode: upper and lower case of 16 MB in nine scripts (case), NFC of the same text decomposed (nfc), code
  points, display width and letters (count). Rust: std, unicode-normalization 0.1, unicode-width 0.2. No C:
  C has no Unicode tables without a library such as ICU. Fledge needs more memory here: C gets a copy of the
  text and writes into a buffer of three times its size, and count makes an array of all code points.
### math

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 5 runs.

<!-- chart: modules-math-time unit=" s" title="math: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![math: run time, s](../charts/modules-math-time.svg)

| Run time | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| explog | 0.111 | 🟢 **0.0859** | 0.0906 | 🔴 2.67 |
| trig | 0.14 | 🟢 **0.0886** | 🟢 **0.091** | 🔴 2.15 |

<!-- chart: modules-math-memory unit=" MB" title="math: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![math: peak memory, MB](../charts/modules-math-memory.svg)

| Peak memory | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| explog | 🟢 **1.16** | 1.41 | 🟢 **1.16** | 🔴 9.41 |
| trig | 🟢 **1.16** | 1.41 | 🟢 **1.16** | 🔴 9.55 |

<!-- chart: modules-math-size unit=" KB" title="math: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![math: size of the program, KB](../charts/modules-math-size.svg)

| Size of the program | fledge | rust | c |
|---|---:|---:|---:|
| explog | 50 | 🔴 425 | 🟢 **33** |
| trig | 50 | 🔴 425 | 🟢 **33** |

<!-- chart: modules-math-tokens unit="" title="math: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![math: source tokens](../charts/modules-math-tokens.svg)

| Source tokens | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| explog | 🟢 **123** | 129 | 137 | 🔴 143 |
| trig | 113 | 110 | 🔴 126 | 🟢 **98** |

### random

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 5 runs.

<!-- chart: modules-random-time unit=" s" title="random: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![random: run time, s](../charts/modules-random-time.svg)

| Run time | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| floats | 0.176 | 🟢 **0.0493** | 0.0598 | 🔴 3.08 |
| ints | 0.232 | 0.149 | 🟢 **0.059** | 🔴 19.2 |
| shuffle | 0.256 | 0.371 | 🟢 **0.176** | 🔴 22.9 |

<!-- chart: modules-random-memory unit=" MB" title="random: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![random: peak memory, MB](../charts/modules-random-memory.svg)

| Peak memory | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| floats | 🟢 **1.16** | 1.41 | 🟢 **1.16** | 🔴 9.52 |
| ints | 🟢 **1.16** | 1.41 | 🟢 **1.16** | 🔴 9.31 |
| shuffle | 🟢 **39.4** | 🟢 **39.6** | 🟢 **39.3** | 🔴 392 |

<!-- chart: modules-random-size unit=" KB" title="random: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![random: size of the program, KB](../charts/modules-random-size.svg)

| Size of the program | fledge | rust | c |
|---|---:|---:|---:|
| floats | 50 | 🔴 425 | 🟢 **33** |
| ints | 50 | 🔴 425 | 🟢 **33** |
| shuffle | 51 | 🔴 425 | 🟢 **33** |

<!-- chart: modules-random-tokens unit="" title="random: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![random: source tokens](../charts/modules-random-tokens.svg)

| Source tokens | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| floats | 70 | 110 | 🔴 370 | 🟢 **52** |
| ints | 72 | 113 | 🔴 470 | 🟢 **54** |
| shuffle | 89 | 160 | 🔴 612 | 🟢 **71** |

### encoding

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 5 runs.

<!-- chart: modules-encoding-time unit=" s" title="encoding: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![encoding: run time, s](../charts/modules-encoding-time.svg)

| Run time | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| base64 | 0.0644 | 🟢 **0.0328** | 0.036 | 🔴 0.131 |
| hex | 0.1 | 🔴 0.416 | 🟢 **0.0677** | 0.0765 |
| numbers | 0.266 | 🟢 **0.0165** | 0.0183 | 🔴 2.26 |

<!-- chart: modules-encoding-memory unit=" MB" title="encoding: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![encoding: peak memory, MB](../charts/modules-encoding-memory.svg)

| Peak memory | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| base64 | 🔴 288 | 🟢 **108** | 🟢 **108** | 116 |
| hex | 🔴 352 | 138 | 🟢 **129** | 137 |
| numbers | 293 | 63.3 | 🟢 **47** | 🔴 1.1e+03 |

<!-- chart: modules-encoding-size unit=" KB" title="encoding: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![encoding: size of the program, KB](../charts/modules-encoding-size.svg)

| Size of the program | fledge | rust | c |
|---|---:|---:|---:|
| base64 | 69 | 🔴 446 | 🟢 **33** |
| hex | 53 | 🔴 445 | 🟢 **33** |
| numbers | 53 | 🔴 425 | 🟢 **33** |

<!-- chart: modules-encoding-tokens unit="" title="encoding: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![encoding: source tokens](../charts/modules-encoding-tokens.svg)

| Source tokens | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| base64 | 🟢 **55** | 90 | 🔴 825 | 58 |
| hex | 53 | 74 | 🔴 399 | 🟢 **49** |
| numbers | 157 | 201 | 🔴 385 | 🟢 **139** |

### time

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 5 runs.

<!-- chart: modules-time-time unit=" s" title="time: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![time: run time, s](../charts/modules-time-time.svg)

| Run time | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| format | 🟢 **0.0694** | 0.351 | 0.441 | 🔴 1.88 |
| now | 🟢 **0.364** | 0.416 | 🟢 **0.373** | 🔴 2.26 |
| parse | 🟢 **0.0569** | 0.173 | 🔴 5.35 | 🔴 5.3 |

<!-- chart: modules-time-memory unit=" MB" title="time: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![time: peak memory, MB](../charts/modules-time-memory.svg)

| Peak memory | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| format | 🔴 69.9 | 2.22 | 🟢 **1.48** | 10.8 |
| now | 🟢 **1.16** | 1.41 | 🟢 **1.16** | 🔴 9.06 |
| parse | 🔴 88.2 | 25.3 | 🟢 **1.52** | 11.3 |

<!-- chart: modules-time-size unit=" KB" title="time: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![time: size of the program, KB](../charts/modules-time-size.svg)

| Size of the program | fledge | rust | c |
|---|---:|---:|---:|
| format | 68 | 🔴 461 | 🟢 **33** |
| now | 52 | 🔴 426 | 🟢 **33** |
| parse | 69 | 🔴 484 | 🟢 **33** |

<!-- chart: modules-time-tokens unit="" title="time: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![time: source tokens](../charts/modules-time-tokens.svg)

| Source tokens | fledge | rust | c | python |
|---|---:|---:|---:|---:|
| format | 102 | 123 | 🔴 153 | 🟢 **98** |
| now | 108 | 137 | 🔴 171 | 🟢 **93** |
| parse | 73 | 104 | 🔴 196 | 🟢 **59** |

### unicode

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 5 runs.

<!-- chart: modules-unicode-time unit=" s" title="unicode: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![unicode: run time, s](../charts/modules-unicode-time.svg)

| Run time | fledge | rust | python |
|---|---:|---:|---:|
| case | 🟢 **0.112** | 🔴 0.217 | 0.193 |
| count | 🟢 **0.128** | 0.199 | 🔴 1.38 |
| nfc | 🟢 **0.104** | 0.2 | 🔴 0.362 |

<!-- chart: modules-unicode-memory unit=" MB" title="unicode: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![unicode: peak memory, MB](../charts/modules-unicode-memory.svg)

| Peak memory | fledge | rust | python |
|---|---:|---:|---:|
| case | 129 | 🟢 **49.5** | 🔴 226 |
| count | 🔴 114 | 🟢 **17.5** | 67 |
| nfc | 86.1 | 🟢 **36** | 🔴 168 |

<!-- chart: modules-unicode-size unit=" KB" title="unicode: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![unicode: size of the program, KB](../charts/modules-unicode-size.svg)

| Size of the program | fledge | rust |
|---|---:|---:|
| case | 🟢 **182** | 🔴 447 |
| count | 🟢 **198** | 🔴 463 |
| nfc | 🟢 **182** | 🔴 560 |

<!-- chart: modules-unicode-tokens unit="" title="unicode: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![unicode: source tokens](../charts/modules-unicode-tokens.svg)

| Source tokens | fledge | rust | python |
|---|---:|---:|---:|
| case | 49 | 🔴 71 | 🟢 **44** |
| count | 🟢 **52** | 🔴 83 | 70 |
| nfc | 🟢 **28** | 🔴 70 | 44 |

## json, config, fs, process, log, cli

Each module has a compiled table (Fledge `build --release`, Fledge `build`, Rust with the usual crate) and an
interpreters table (`fledge run --interpret`, `fledge run` as the reference, Python 3.15, PHP 8.6, Node 22,
Bun 1.4, Lua 5.5, LuaJIT 2.1, Ruby 3.4), each language with its usual library. A dash: no such library comes
with it (no JSON or TOML in Lua, no folders in Lua, no TOML in Python before 3.11 or in PHP, Node, Ruby, no help
text in Node). Ruby here is an x86-64 build that runs through Rosetta, so its times are too high by a part.
Machine: Apple M3 Ultra, 96 GB, macOS 15.6; rustc 1.99.1. Load average 16–23 during the runs (other agents were
building), so the times are medians of 3 runs and differences under ~10% mean little.

- **json** (`gen.py`: 10.5 MB, an array of 32,000 user records). `parse`: into dynamic values, then sums
  (`json.parse`, `serde_json::Value`, `json.load`, `JSON.parse`, `json_decode`, `JSON.parse` in Ruby). `read`:
  straight into structs (`json.read([User], text)`, `#[derive(Deserialize)]`; dataclasses, classes and Structs
  filled from the parsed values). `write`: read into structs, then write compact JSON.
- **config**. `toml`: 2.5 MB of TOML, 20,000 `[[servers]]` tables, into structs (`config.read`, the `toml` crate
  with serde, `tomllib`, `Bun.TOML`). `env`: a .env file of 200,000 variables (`config.parse_env`, `dotenvy`;
  the others have no .env reader that returns the values, so a loop of 15 lines).
- **fs** (a tree of 20,000 files of 0–2,000 bytes in 200 folders). `walk`: every file and its size (`fs.walk` and
  `fs.info`, `walkdir`, `os.walk`, `readdirSync` with `recursive`, `RecursiveDirectoryIterator`, `Find`).
  `copy`: copy the tree, count the copies, remove them (`fs.copy` and `fs.remove`, `walkdir` with `std::fs`,
  `shutil`, `cpSync`, by hand in PHP, `FileUtils`).
- **process**. `spawn`: run `echo` 1,000 times and keep its output. `capture`: run `cat` on a 20 MB file 10
  times and keep the output (`process.run`, `std::process::Command`, `subprocess`, `spawnSync`, `proc_open`,
  `io.popen`, `Open3`). Starting a process costs about 2 ms on macOS, the same for all.
- **log**. `text`: 200,000 messages with a field to a file, a quarter of them below the level. `jsonl`: 200,000
  messages as JSON lines (`log`, `log` with `simplelog` and with a small serde_json logger, `logging`, `error_log`,
  `Logger`; Node has no logger: a write per line). Fledge writes each line at once, unbuffered, as the others do.
  simplelog spends most of its time finding the local time zone for each line.
- **cli**. `parse`: 100,000 command lines against 8 options (`cli.parse_args`, `clap` with derive, `argparse`,
  `util.parseArgs`, `OptionParser`). `help`: declare the options and make the --help text, 20,000 times.

### json

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 3 runs.

#### json: compiled

<!-- chart: modules-json-time unit=" s" title="json, compiled: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![json, compiled: run time, s](../charts/modules-json-time.svg)

| Run time | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **0.0363** | 0.0562 | 🔴 0.073 |
| read | 🟢 **0.0255** | 🔴 0.0485 | 0.0313 |
| write | 0.0551 | 🔴 0.0918 | 🟢 **0.0407** |

<!-- chart: modules-json-memory unit=" MB" title="json, compiled: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![json, compiled: peak memory, MB](../charts/modules-json-memory.svg)

| Peak memory | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 67 | 67.1 | 68.1 |
| read | 🔴 33.4 | 🔴 33.4 | 🟢 **26.2** |
| write | 🔴 77.5 | 🔴 77.5 | 🟢 **34.2** |

<!-- chart: modules-json-size unit=" KB" title="json, compiled: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![json, compiled: size of the program, KB](../charts/modules-json-size.svg)

| Size of the program | fledge --release | fledge | rust |
|---|---:|---:|---:|
| parse | 🟢 **88** | 145 | 🔴 485 |
| read | 🟢 **91** | 162 | 🔴 545 |
| write | 🟢 **108** | 162 | 🔴 546 |

<!-- chart: modules-json-tokens unit="" title="json, compiled: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![json, compiled: source tokens](../charts/modules-json-tokens.svg)

| Source tokens | fledge | rust |
|---|---:|---:|
| parse | 🔴 149 | 🟢 **138** |
| read | 🟢 **145** | 🔴 211 |
| write | 🟢 **106** | 🔴 168 |

#### json: interpreters

<!-- chart: modules-json-interp-time unit=" s" title="json, interpreters: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![json, interpreters: run time, s](../charts/modules-json-interp-time.svg)

| Run time | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| parse | 🔴 0.45 | 0.0654 | 0.11 | 0.107 | 0.103 | 🟢 **0.0365** | 0.27 |
| read | 🔴 0.411 | 0.0563 | 0.212 | 0.127 | 0.113 | 🟢 **0.0408** | 0.337 |
| write | 🔴 0.655 | 0.105 | 0.38 | 0.141 | 0.138 | 🟢 **0.0503** | 0.469 |

<!-- chart: modules-json-interp-memory unit=" MB" title="json, interpreters: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![json, interpreters: peak memory, MB](../charts/modules-json-interp-memory.svg)

| Peak memory | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| parse | 70.4 | 78 | 66.9 | 93.3 | 🔴 102 | 🟢 **61.8** | 73.9 |
| read | 🟢 **38.3** | 45.8 | 75.7 | 94 | 🔴 105 | 72.4 | 98.2 |
| write | 🟢 **82.8** | 91.1 | 92.6 | 103 | 🔴 118 | 87.7 | 🔴 119 |

<!-- chart: modules-json-interp-tokens unit="" title="json, interpreters: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![json, interpreters: source tokens](../charts/modules-json-interp-tokens.svg)

| Source tokens | fledge | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|
| parse | 🔴 149 | 🟢 **58** | 89 | 72 | 🟢 **57** |
| read | 145 | 165 | 🔴 212 | 189 | 🟢 **134** |
| write | 🟢 **106** | 174 | 🔴 186 | 156 | 135 |

### config

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 3 runs.

#### config: compiled

<!-- chart: modules-config-time unit=" s" title="config, compiled: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![config, compiled: run time, s](../charts/modules-config-time.svg)

| Run time | fledge --release | fledge | rust |
|---|---:|---:|---:|
| env | 🟢 **0.0248** | 0.038 | 🔴 0.143 |
| toml | 🟢 **0.0408** | 🔴 0.0621 | 0.0601 |

<!-- chart: modules-config-memory unit=" MB" title="config, compiled: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![config, compiled: peak memory, MB](../charts/modules-config-memory.svg)

| Peak memory | fledge --release | fledge | rust |
|---|---:|---:|---:|
| env | 🔴 38 | 🔴 38 | 🟢 **36.2** |
| toml | 🟢 **63.5** | 🟢 **63.7** | 🔴 137 |

<!-- chart: modules-config-size unit=" KB" title="config, compiled: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![config, compiled: size of the program, KB](../charts/modules-config-size.svg)

| Size of the program | fledge --release | fledge | rust |
|---|---:|---:|---:|
| env | 🟢 **69** | 178 | 🔴 467 |
| toml | 🟢 **129** | 179 | 🔴 668 |

<!-- chart: modules-config-tokens unit="" title="config, compiled: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![config, compiled: source tokens](../charts/modules-config-tokens.svg)

| Source tokens | fledge | rust |
|---|---:|---:|
| env | 🟢 **62** | 🔴 89 |
| toml | 🟢 **157** | 🔴 240 |

#### config: interpreters

<!-- chart: modules-config-interp-time unit=" s" title="config, interpreters: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![config, interpreters: run time, s](../charts/modules-config-interp-time.svg)

| Run time | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| env | 0.272 | 🟢 **0.0481** | 0.151 | 0.104 | 0.162 | 0.0733 | 0.645 | 0.594 | 🔴 0.76 |
| toml | 🔴 0.505 | 0.073 | 0.446 | – | – | 🟢 **0.0475** | – | – | – |

<!-- chart: modules-config-interp-memory unit=" MB" title="config, interpreters: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![config, interpreters: peak memory, MB](../charts/modules-config-interp-memory.svg)

| Peak memory | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| env | 🟢 **42.3** | 53.6 | 50.9 | 69.7 | 🔴 136 | 103 | 46.2 | 🟢 **41.3** | 83.1 |
| toml | 70.3 | 81.4 | 🟢 **44.7** | – | – | 🔴 92.1 | – | – | – |

<!-- chart: modules-config-interp-tokens unit="" title="config, interpreters: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![config, interpreters: source tokens](../charts/modules-config-interp-tokens.svg)

| Source tokens | fledge | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| env | 🟢 **62** | 141 | 215 | 191 | 🔴 243 | 145 |
| toml | 🔴 157 | 🟢 **66** | – | – | – | – |

### fs

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 3 runs.

#### fs: compiled

<!-- chart: modules-fs-time unit=" s" title="fs, compiled: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![fs, compiled: run time, s](../charts/modules-fs-time.svg)

| Run time | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| copy | 🟢 **4.09** | 🟢 **3.99** | 🔴 4.16 | – |
| walk | 0.0831 | 0.0817 | 🔴 0.0886 | 🟢 **0.0382** |

<!-- chart: modules-fs-memory unit=" MB" title="fs, compiled: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![fs, compiled: peak memory, MB](../charts/modules-fs-memory.svg)

| Peak memory | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| copy | 🔴 7.25 | 🔴 7.39 | 🟢 **3.2** | – |
| walk | 🔴 6.61 | 6.06 | 2.91 | 🟢 **2.33** |

<!-- chart: modules-fs-size unit=" KB" title="fs, compiled: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![fs, compiled: size of the program, KB](../charts/modules-fs-size.svg)

| Size of the program | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| copy | 🟢 **71** | 145 | 🔴 488 | – |
| walk | 54 | 145 | 🔴 469 | 🟢 **33** |

<!-- chart: modules-fs-tokens unit="" title="fs, compiled: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![fs, compiled: source tokens](../charts/modules-fs-tokens.svg)

| Source tokens | fledge | rust | c |
|---|---:|---:|---:|
| copy | 🟢 **46** | 🔴 190 | – |
| walk | 🟢 **62** | 103 | 🔴 155 |

#### fs: interpreters

<!-- chart: modules-fs-interp-time unit=" s" title="fs, interpreters: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![fs, interpreters: run time, s](../charts/modules-fs-interp-time.svg)

| Run time | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| copy | 3.83 | 3.72 | 🔴 5.73 | 4.36 | 4.77 | 🟢 **1.3** | 🔴 5.58 |
| walk | 🟢 **0.0869** | 🟢 **0.0851** | 0.119 | 0.151 | 0.256 | 0.1 | 🔴 0.326 |

<!-- chart: modules-fs-interp-memory unit=" MB" title="fs, interpreters: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![fs, interpreters: peak memory, MB](../charts/modules-fs-interp-memory.svg)

| Peak memory | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| copy | 🟢 **9.8** | 14.7 | 15.3 | 27.9 | 🔴 55.5 | 36.1 | 24.7 |
| walk | 🟢 **9.16** | 14.6 | 11.4 | 23.5 | 🔴 51.2 | 34.5 | 20.5 |

<!-- chart: modules-fs-interp-tokens unit="" title="fs, interpreters: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![fs, interpreters: source tokens](../charts/modules-fs-interp-tokens.svg)

| Source tokens | fledge | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|
| copy | 🟢 **46** | 53 | 🔴 223 | 78 | 57 |
| walk | 62 | 🟢 **60** | 88 | 🔴 97 | 🟢 **61** |

### process

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 3 runs.

#### process: compiled

<!-- chart: modules-process-time unit=" s" title="process, compiled: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![process, compiled: run time, s](../charts/modules-process-time.svg)

| Run time | fledge --release | fledge | rust |
|---|---:|---:|---:|
| capture | 🟢 **0.158** | 🟢 **0.158** | 🔴 0.178 |
| spawn | 2.56 | 2.51 | 2.49 |

<!-- chart: modules-process-memory unit=" MB" title="process, compiled: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![process, compiled: peak memory, MB](../charts/modules-process-memory.svg)

| Peak memory | fledge --release | fledge | rust |
|---|---:|---:|---:|
| capture | 🔴 278 | 🔴 278 | 🟢 **90.1** |
| spawn | 🔴 3.06 | 🔴 3.09 | 🟢 **2.95** |

<!-- chart: modules-process-size unit=" KB" title="process, compiled: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![process, compiled: size of the program, KB](../charts/modules-process-size.svg)

| Size of the program | fledge --release | fledge | rust |
|---|---:|---:|---:|
| capture | 🟢 **54** | 145 | 🔴 468 |
| spawn | 🟢 **54** | 145 | 🔴 466 |

<!-- chart: modules-process-tokens unit="" title="process, compiled: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![process, compiled: source tokens](../charts/modules-process-tokens.svg)

| Source tokens | fledge | rust |
|---|---:|---:|
| capture | 🟢 **52** | 🔴 78 |
| spawn | 🟢 **49** | 🔴 63 |

#### process: interpreters

<!-- chart: modules-process-interp-time unit=" s" title="process, interpreters: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![process, interpreters: run time, s](../charts/modules-process-interp-time.svg)

| Run time | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| capture | 0.166 | 0.163 | 0.257 | 0.194 | 0.184 | 🟢 **0.0987** | 0.148 | 0.218 | 🔴 0.998 |
| spawn | 2.35 | 2.32 | 3.24 | 2.37 | 2.67 | 🟢 **1.55** | 3.12 | 3.18 | 🔴 31.4 |

<!-- chart: modules-process-interp-memory unit=" MB" title="process, interpreters: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![process, interpreters: peak memory, MB](../charts/modules-process-interp-memory.svg)

| Peak memory | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| capture | 🔴 280 | 🔴 277 | 109 | 🟢 **49.9** | 203 | 251 | 239 | 65.1 | 106 |
| spawn | 5.16 | 9.39 | 17.4 | 23.4 | 🔴 47.6 | 39.6 | 🟢 **3.17** | 3.39 | 19.9 |

<!-- chart: modules-process-interp-tokens unit="" title="process, interpreters: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![process, interpreters: source tokens](../charts/modules-process-interp-tokens.svg)

| Source tokens | fledge | python | php | js | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| capture | 52 | 37 | 🔴 125 | 67 | 58 | 🟢 **35** |
| spawn | 49 | 🟢 **32** | 🔴 123 | 54 | 52 | 36 |

### log

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 3 runs.

#### log: compiled

<!-- chart: modules-log-time unit=" s" title="log, compiled: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![log, compiled: run time, s](../charts/modules-log-time.svg)

| Run time | fledge --release | fledge | rust |
|---|---:|---:|---:|
| jsonl | 🟢 **0.372** | 🟢 **0.377** | 🔴 0.631 |
| text | 🟢 **0.27** | 🟢 **0.267** | 🔴 2.15 |

<!-- chart: modules-log-memory unit=" MB" title="log, compiled: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![log, compiled: peak memory, MB](../charts/modules-log-memory.svg)

| Peak memory | fledge --release | fledge | rust |
|---|---:|---:|---:|
| jsonl | 🔴 64.6 | 🔴 64.7 | 🟢 **15.9** |
| text | 🔴 38.2 | 🔴 38.3 | 🟢 **7.69** |

<!-- chart: modules-log-size unit=" KB" title="log, compiled: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![log, compiled: size of the program, KB](../charts/modules-log-size.svg)

| Size of the program | fledge --release | fledge | rust |
|---|---:|---:|---:|
| jsonl | 🟢 **70** | 162 | 🔴 486 |
| text | 🟢 **70** | 162 | 🔴 487 |

<!-- chart: modules-log-tokens unit="" title="log, compiled: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![log, compiled: source tokens](../charts/modules-log-tokens.svg)

| Source tokens | fledge | rust |
|---|---:|---:|
| jsonl | 🟢 **83** | 🔴 290 |
| text | 🟢 **103** | 🔴 145 |

#### log: interpreters

<!-- chart: modules-log-interp-time unit=" s" title="log, interpreters: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![log, interpreters: run time, s](../charts/modules-log-interp-time.svg)

| Run time | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| jsonl | 0.604 | 🟢 **0.395** | 1.83 | 🔴 7.54 | 0.597 | 0.416 | 1.34 |
| text | 0.364 | 🟢 **0.276** | 1.18 | 🔴 4.86 | 0.424 | 0.288 | 1.12 |

<!-- chart: modules-log-interp-memory unit=" MB" title="log, interpreters: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![log, interpreters: peak memory, MB](../charts/modules-log-interp-memory.svg)

| Peak memory | fledge interp | fledge run | python | php | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| jsonl | 68 | 75.7 | 🟢 **16.4** | 67.5 | 🔴 128 | 75.4 | 22 |
| text | 41.9 | 49.1 | 🟢 **16** | 44.8 | 🔴 83.7 | 59 | 23.1 |

<!-- chart: modules-log-interp-tokens unit="" title="log, interpreters: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![log, interpreters: source tokens](../charts/modules-log-interp-tokens.svg)

| Source tokens | fledge | python | php | js | ruby |
|---|---:|---:|---:|---:|---:|
| jsonl | 🟢 **83** | 🔴 133 | 🔴 134 | 114 | 116 |
| text | 103 | 112 | 🔴 202 | 163 | 🟢 **86** |

### cli

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie. Run time is the median of 3 runs.

#### cli: compiled

<!-- chart: modules-cli-time unit=" s" title="cli, compiled: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![cli, compiled: run time, s](../charts/modules-cli-time.svg)

| Run time | fledge --release | fledge | rust |
|---|---:|---:|---:|
| help | 🟢 **0.0247** | 0.0313 | 🔴 0.454 |
| parse | 🟢 **0.0296** | 0.0467 | 🔴 1.05 |

<!-- chart: modules-cli-memory unit=" MB" title="cli, compiled: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![cli, compiled: peak memory, MB](../charts/modules-cli-memory.svg)

| Peak memory | fledge --release | fledge | rust |
|---|---:|---:|---:|
| help | 🔴 62 | 🔴 62.6 | 🟢 **3.59** |
| parse | 🔴 88.8 | 🔴 89 | 🟢 **3.69** |

<!-- chart: modules-cli-size unit=" KB" title="cli, compiled: size of the program, KB" caption="arm64 Darwin, 2026-12-18" -->
![cli, compiled: size of the program, KB](../charts/modules-cli-size.svg)

| Size of the program | fledge --release | fledge | rust |
|---|---:|---:|---:|
| help | 🟢 **70** | 144 | 🔴 629 |
| parse | 🟢 **72** | 144 | 🔴 787 |

<!-- chart: modules-cli-tokens unit="" title="cli, compiled: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![cli, compiled: source tokens](../charts/modules-cli-tokens.svg)

| Source tokens | fledge | rust |
|---|---:|---:|
| help | 190 | 191 |
| parse | 🔴 331 | 🟢 **306** |

#### cli: interpreters

<!-- chart: modules-cli-interp-time unit=" s" title="cli, interpreters: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![cli, interpreters: run time, s](../charts/modules-cli-interp-time.svg)

| Run time | fledge interp | fledge run | python | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|
| help | 0.126 | 🟢 **0.0357** | 🔴 3.94 | – | – | 2.72 |
| parse | 0.207 | 🟢 **0.0557** | 1.35 | 0.339 | 0.188 | 🔴 2.38 |

<!-- chart: modules-cli-interp-memory unit=" MB" title="cli, interpreters: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![cli, interpreters: peak memory, MB](../charts/modules-cli-interp-memory.svg)

| Peak memory | fledge interp | fledge run | python | node | bun | ruby |
|---|---:|---:|---:|---:|---:|---:|
| help | 66 | 🔴 72.9 | 🟢 **19** | – | – | 20.5 |
| parse | 91.9 | 🔴 98.3 | 🟢 **14.6** | 48.4 | 36.1 | 19.8 |

<!-- chart: modules-cli-interp-tokens unit="" title="cli, interpreters: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![cli, interpreters: source tokens](../charts/modules-cli-interp-tokens.svg)

| Source tokens | fledge | python | js | ruby |
|---|---:|---:|---:|---:|
| help | 190 | 🔴 200 | – | 🟢 **159** |
| parse | 331 | 🟢 **280** | 🟢 **273** | 🔴 349 |
