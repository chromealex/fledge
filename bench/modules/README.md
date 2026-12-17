# Benchmarks of the standard modules

`bench/run.py --modules [name ...] [--runs N]` builds and runs every workload of bench/modules/NAME/ in Fledge
(`build --release`), Rust (`cargo --release`, with the crates named below), C (`clang -O3`, where natural) and
Python 3, checks that all print the same, and prints the tables below. Run time is the median of the runs, one
unmeasured run before them; memory is the peak resident size; tokens are o200k tokens of the source without
comments and blank lines.

Results of 2026-12-18 on an Apple M3 Ultra (28 cores, 96 GB), macOS 15.6, rustc 1.99.1, Apple clang 17,
Python 3.10, median of 5 runs. The machine was shared with other jobs (load average about 15 of 28 cores).

## math, random, encoding, time, unicode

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
