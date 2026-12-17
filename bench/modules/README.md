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

## crypto

Workloads: hash: SHA-256 and BLAKE2b of 64 MB, four times; password: Argon2id (t=2, 64 MB) of 8 passwords, each checked twice; sign: Ed25519 sign and two verifies of 20,000 messages; encrypt: XChaCha20-Poly1305 of 64 MB in pieces of 1 MB and back. Fledge and C call libsodium; Rust uses the RustCrypto crates (sha2 uses the SHA instructions of ARM, which libsodium does not); Python hashlib; PHP its sodium extension; Node and Ruby OpenSSL. A language without a usual library for a workload (Python, Node and Ruby for Argon2, Lua for all of them) has no value there.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled: run time, seconds

<!-- chart: crypto-time unit=" s" title="crypto: Compiled: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Compiled: run time, seconds](../charts/crypto-time.svg)

| | fledge --release | fledge | rust | c |
|---|---:|---:|---:|---:|
| encrypt | 🔴 0.322 | 🔴 0.32 | 🟢 **0.281** | 🟢 **0.265** |
| hash | 🔴 0.964 | 🔴 0.978 | 🟢 **0.833** | 🔴 0.949 |
| password | 1.42 | 1.43 | 1.31 | 1.43 |
| sign | 🔴 1.69 | 🔴 1.68 | 🟢 **1.29** | 🔴 1.71 |

### Interpreters: run time, seconds

<!-- chart: crypto-interp-time unit=" s" title="crypto: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19; median of 5 runs" -->
![crypto: Interpreters: run time, seconds](../charts/crypto-interp-time.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| encrypt | 🔴 0.402 | 🔴 0.404 | – | 🟢 **0.358** | – | – |
| hash | 1.04 | 1.06 | 🟢 **0.423** | 🔴 1.19 | – | – |
| password | 1.47 | 1.5 | – | 1.47 | – | – |
| sign | 🟢 **1.8** | 🟢 **1.79** | – | 🟢 **1.75** | 🔴 3.96 | 🔴 3.77 |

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
| archive | 🟢 **0.133** | 🟢 **0.136** | 🔴 0.141 | 🟢 **0.124** |
| compress | 0.374 | 0.378 | 0.385 | 0.359 |
| decompress | 🔴 0.0638 | 🔴 0.0643 | 🔴 0.0666 | 🟢 **0.0403** |

### Interpreters: run time, seconds

<!-- chart: zip-interp-time unit=" s" title="zip: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23; median of 5 runs" -->
![zip: Interpreters: run time, seconds](../charts/zip-interp-time.svg)

| | fledge interp | fledge run | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|
| archive | 🔴 0.298 | 🔴 0.29 | 🟢 **0.178** | 🟢 **0.181** | – | – |
| compress | 🔴 0.539 | 🔴 0.533 | 🟢 **0.388** | 🟢 **0.445** | 🟢 **0.431** | 🔴 0.548 |
| decompress | 🔴 0.219 | 🔴 0.225 | 🟢 **0.074** | 0.0954 | 0.116 | 🔴 0.214 |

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
| insert | 0.0808 | 0.0851 | 0.0811 | 0.0833 |
| lookup | 0.544 | 0.536 | 0.516 | 0.525 |
| query | 0.198 | 🔴 0.212 | 0.13 | 🟢 **0.104** |

### Interpreters: run time, seconds

<!-- chart: sqlite-interp-time unit=" s" title="sqlite: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21; median of 5 runs" -->
![sqlite: Interpreters: run time, seconds](../charts/sqlite-interp-time.svg)

| | fledge interp | fledge run | python | php | node |
|---|---:|---:|---:|---:|---:|
| insert | 🔴 0.256 | 🟢 **0.126** | 0.202 | 0.167 | 0.185 |
| lookup | 🟢 **0.708** | 🟢 **0.641** | 🟢 **0.64** | 🔴 0.994 | 🟢 **0.644** |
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
| insert | 0.395 | 0.383 | 0.787 | 0.359 |
| lookup | 🟢 **0.4** | 🟢 **0.412** | 🔴 0.816 | 🟢 **0.383** |
| query | 🔴 0.0706 | 🔴 0.0738 | 🟢 **0.0564** | 🟢 **0.0563** |

### Interpreters: run time, seconds

<!-- chart: postgres-interp-time unit=" s" title="postgres: Interpreters: run time, seconds" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 20; median of 5 runs" -->
![postgres: Interpreters: run time, seconds](../charts/postgres-interp-time.svg)

| | fledge interp | fledge run | php |
|---|---:|---:|---:|
| insert | 0.555 | 0.478 | 0.431 |
| lookup | 0.526 | 0.481 | 0.442 |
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

