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

## vector

`particles`: particles moved in steps: add, scale, normalize, dot and a bounce per particle and step.
`transform`: each frame a model matrix from a quaternion, a camera (`look_at`) and a projection, then points
projected. Compiled: 200k particles x 100 steps, 1M points x 100 frames; C uses structs by value, Rust glam's f64
types. Interpreters: 1/5 of both counts, each language with a small vector class (Lua a metatable, Ruby a Struct).
All print the same numbers.

A Fledge struct is shared, not a value, so every `add3` makes a new one; `vector.set3(pos[i], p)` copies into the
old one instead of keeping each new vector (22 MB instead of 3.2 GB). The rest of the gap to C and glam in
`particles` is making those temporaries; `transform`, where they stay in registers, is within 1.3 times of C.

Two tables per measure: compiled (Fledge `build --release` and `build`, C, Rust) and interpreters (bench/modules/interpreters.py: `fledge run --interpret`, `fledge run` (JIT) for reference, Python 3.10, PHP 8.6, Node.js 22, Bun, Lua 5.5, LuaJIT 2.1, Ruby 3.4). Apple M3 Ultra, macOS 15.6, rustc 1.99.1, Apple clang 17, 2026-12-18, load 16 to 23 (other agents); median of 5 runs.

### vector: run time, seconds

<!-- chart: vector-run-time unit=" s" title="vector: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.0" -->
![vector: run time, seconds](../charts/vector-run-time.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| particles, 200k x 100 | 0.291 | 🔴 0.739 | 0.104 | 🟢 **0.0601** |
| transform, 1000k x 100 | 0.232 | 🔴 0.835 | 0.184 | 🟢 **0.153** |

### vector: peak memory, MB

<!-- chart: vector-memory unit=" MB" title="vector: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.0" -->
![vector: peak memory, MB](../charts/vector-memory.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| particles | 🔴 21.5 | 🔴 21.6 | 🟢 **10.3** | 🟢 **10.6** |
| transform | 🔴 32.8 | 🔴 32.8 | 🟢 **24.1** | 🟢 **24.3** |

### vector: size of the program, KB

<!-- chart: vector-size unit=" KB" title="vector: size of the program, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.0" -->
![vector: size of the program, KB](../charts/vector-size.svg)

| | fledge --release | fledge | c | rust glam |
|---|---:|---:|---:|---:|
| vec | 68 | 144 | 🟢 **33** | 🔴 444 |

### vector: size of the source

<!-- chart: vector-source unit="" title="vector: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 20.0" -->
![vector: size of the source](../charts/vector-source.svg)

| | fledge --release | c | rust glam |
|---|---:|---:|---:|
| lines | 60 | 🔴 95 | 🟢 **44** |
| tokens | 🟢 **784** | 🔴 2037 | 🟢 **799** |

### vector, interpreters: run time, seconds

<!-- chart: vector-interp-run-time unit=" s" title="vector, interpreters: run time, seconds" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23.4" -->
![vector, interpreters: run time, seconds](../charts/vector-interp-run-time.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| particles, 40k x 20 | 0.263 | 🟢 **0.0365** | 1.43 | 0.655 | 0.234 | 0.0977 | 🔴 2.53 | 0.133 | 2.4 |
| transform, 200k x 20 | 0.474 | 0.0428 | 🔴 2.19 | 0.535 | 0.116 | 0.042 | 0.78 | 🟢 **0.0321** | 2.1 |

### vector, interpreters: peak memory, MB

<!-- chart: vector-interp-memory unit=" MB" title="vector, interpreters: peak memory, MB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23.4" -->
![vector, interpreters: peak memory, MB](../charts/vector-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | bun | lua | luajit | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| particles | 🟢 **8.7** | 13.6 | 22.8 | 33.5 | 🔴 139.9 | 69.1 | 53.7 | 47.9 | 25.0 |
| transform | 🟢 **12.1** | 16.7 | 41.8 | 48.0 | 🔴 96.6 | 46.2 | 34.1 | 37.4 | 32.5 |

### vector, interpreters: size of the source

<!-- chart: vector-interp-source unit="" title="vector, interpreters: size of the source" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 23.4" -->
![vector, interpreters: size of the source](../charts/vector-interp-source.svg)

| | fledge interp | python | php | node | lua | ruby |
|---|---:|---:|---:|---:|---:|---:|
| lines | 🟢 **60** | 65 | 67 | 64 | 🔴 78 | 72 |
| tokens | 🟢 **784** | 1488 | 🔴 2091 | 1645 | 1652 | 1440 |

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

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: zip-time unit=" s" title="zip: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Compiled: run time, seconds](../charts/zip-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| archive | 0.133 | 0.136 | 🔴 0.141 | 🟢 **0.124** |
| compress | 🔴 0.374 | 🔴 0.378 | 🔴 0.385 | 🟢 **0.359** |
| decompress | 0.0638 | 0.0643 | 🔴 0.0666 | 🟢 **0.0403** |

### Interpreters: run time, seconds

<!-- chart: zip-interp-time unit=" s" title="zip: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Interpreters: run time, seconds](../charts/zip-interp-time.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| archive | 🔴 0.298 | 🔴 0.29 | 🟢 **0.178** | 🟢 **0.181** | – | – |
| compress | 🔴 0.539 | 🔴 0.533 | 🟢 **0.388** | 0.445 | 0.431 | 🔴 0.548 |
| decompress | 🔴 0.219 | 🔴 0.225 | 🟢 **0.074** | 0.0954 | 0.116 | 0.214 |

### Compiled: peak memory, MB

<!-- chart: zip-memory unit=" MB" title="zip: Compiled: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Compiled: peak memory, MB](../charts/zip-memory.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| archive | 🔴 72.9 | 🔴 73.4 | 45.5 | 🟢 **17.2** |
| compress | 🔴 178 | 🔴 178 | 78.5 | 🟢 **69.5** |
| decompress | 🔴 126 | 🔴 126 | 45.9 | 🟢 **37.3** |

### Interpreters: peak memory, MB

<!-- chart: zip-interp-memory unit=" MB" title="zip: Interpreters: peak memory, MB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Interpreters: peak memory, MB](../charts/zip-interp-memory.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| archive | 75.4 | 🔴 78.8 | 🟢 **52.7** | 🔴 77.1 | – | – |
| compress | 🔴 181 | 🔴 185 | 🟢 **119** | 123 | 140 | 126 |
| decompress | 129 | 134 | 81.4 | 90.8 | 🔴 139 | 🟢 **68.2** |

### Compiled: size of the program, KB

<!-- chart: zip-size unit=" KB" title="zip: Compiled: size of the program, KB" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Compiled: size of the program, KB](../charts/zip-size.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| archive | 54 | 146 | 🔴 775 | 🟢 **34** |
| compress | 53 | 146 | 🔴 535 | 🟢 **34** |
| decompress | 53 | 146 | 🔴 498 | 🟢 **33** |

### Compiled: source tokens

<!-- chart: zip-compiled-tokens unit="" title="zip: Compiled: source tokens" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Compiled: source tokens](../charts/zip-compiled-tokens.svg)

| | fledge | rust | c |
|---|---:|---:|---:|
| archive | 🟢 **150** | 264 | 🔴 395 |
| compress | 🟢 **47** | 146 | 🔴 403 |
| decompress | 🟢 **47** | 103 | 🔴 353 |

### Compiled: source lines

<!-- chart: zip-compiled-lines unit="" title="zip: Compiled: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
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

<!-- chart: zip-interp-lines unit="" title="zip: Interpreters: source lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Interpreters: source lines](../charts/zip-interp-lines.svg)

| | fledge | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|
| archive | 🔴 17 | 🟢 **13** | 🟢 **13** | – | – |
| compress | 🔴 7 | 5 | 🟢 **3** | 5 | 5 |
| decompress | 🔴 6 | 4 | 🟢 **2** | 4 | 4 |

## sqlite

Workloads: insert: 200,000 inserts with parameters in one transaction into a new file; query: all 200,000 rows of a table read five times; lookup: 100,000 rows read by primary key. Fledge, C and Rust (rusqlite) use SQLite 3.54 of Homebrew; Python, PHP and Node (node:sqlite) the SQLite built into them. Lua and Ruby have no SQLite without packages. Fledge's `sqlite.rows` gives all rows of a query at once, as `[[sqlite.Value]]`, so query keeps 200,000 rows in memory (140 MB) where C and Rust read one row at a time.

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

