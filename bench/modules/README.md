# Benchmarks of the standard modules

`bench/run.py --modules [name ...] [--runs N] [--readme]` (or `bench/modules/run.py`) builds and runs every
workload of bench/modules/<module>/ in Fledge (`build --release`), Rust (well-known crates, cargo --release),
C (the same C library as the Fledge module, clang -O3) and Python, checks that all print the same, and writes
one section per module here, with charts. Time is wall time of the whole program, memory its peak resident set,
size the built program (Python: none), tokens o200k of the source without comments.

Machine: Apple M3 Ultra (28 cores), macOS 15.6, 2026-12-18; Rust 1.99.1, Apple clang 17, Python 3.10;
SQLite 3.54 and libpq 17 from Homebrew, zlib of macOS, libzip 1.12, libsodium 1.0.22, PostgreSQL 17 server
on a Unix socket (fsync off). Up to 12 other agents shared the machine (load average about 14).

Notes:
- The Fledge and C programs call the same C libraries; their difference is the cost of the module.
- crypto: Rust uses the RustCrypto crates (sha2 with the SHA instructions of ARM, blake2, argon2, ed25519-dalek,
  chacha20poly1305), C and Fledge use libsodium, Python hashlib. Python has no Argon2, Ed25519 or AEAD in its
  standard library, so those rows have no Python value.
- zip: Rust uses flate2 (miniz_oxide) and the zip crate; C zlib and libzip; Python gzip and zipfile.
- postgres: Rust uses the postgres crate; Python has no PostgreSQL driver in its standard library.

### crypto

Median of 5 runs. 🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

<!-- chart: modules-crypto-time unit=" s" title="crypto: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![crypto: run time, s](../charts/modules-crypto-time.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| encrypt | 🔴 0.316 | 0.281 | 🟢 **0.267** | – |
| hash | 🔴 0.943 | 0.815 | 🔴 0.934 | 🟢 **0.411** |
| password | 🟢 **1.47** | 🟢 **1.31** | 🔴 1.48 | – |
| sign | 🔴 1.69 | 🟢 **1.29** | 🔴 1.69 | – |

<!-- chart: modules-crypto-memory unit=" MB" title="crypto: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![crypto: peak memory, MB](../charts/modules-crypto-memory.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| encrypt | 🔴 522 | 105 | 🟢 **67.4** | – |
| hash | 🔴 129 | 🟢 **65.6** | 🟢 **65.3** | 76.1 |
| password | 68 | 65.9 | 68.1 | – |
| sign | 🟢 **1.42** | 🔴 2.19 | 🟢 **1.38** | – |

<!-- chart: modules-crypto-size unit=" KB" title="crypto: program size, KB" caption="arm64 Darwin, 2026-12-18" -->
![crypto: program size, KB](../charts/modules-crypto-size.svg)

| workload | Fledge | Rust | C |
|---|---:|---:|---:|
| encrypt | 53 | 🔴 448 | 🟢 **34** |
| hash | 52 | 🔴 461 | 🟢 **33** |
| password | 52 | 🔴 501 | 🟢 **33** |
| sign | 52 | 🔴 519 | 🟢 **33** |

<!-- chart: modules-crypto-tokens unit="" title="crypto: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![crypto: source tokens](../charts/modules-crypto-tokens.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| encrypt | 🟢 **113** | 223 | 🔴 375 | – |
| hash | 70 | 163 | 🔴 228 | 🟢 **65** |
| password | 🟢 **82** | 213 | 🔴 231 | – |
| sign | 🟢 **94** | 131 | 🔴 222 | – |

<!-- chart: modules-crypto-lines unit="" title="crypto: source lines" caption="arm64 Darwin, 2026-12-18" -->
![crypto: source lines](../charts/modules-crypto-lines.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| encrypt | 🟢 **16** | 19 | 🔴 32 | – |
| hash | 12 | 15 | 🔴 22 | 🟢 **7** |
| password | 🟢 **12** | 16 | 🔴 18 | – |
| sign | 🟢 **13** | 14 | 🔴 20 | – |

### zip

Median of 5 runs. 🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

<!-- chart: modules-zip-time unit=" s" title="zip: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![zip: run time, s](../charts/modules-zip-time.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| archive | 0.122 | 0.121 | 🟢 **0.112** | 🔴 0.161 |
| compress | 0.356 | 🔴 0.369 | 🟢 **0.341** | 🔴 0.37 |
| decompress | 0.0601 | 0.0638 | 🟢 **0.0387** | 🔴 0.0686 |

<!-- chart: modules-zip-memory unit=" MB" title="zip: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![zip: peak memory, MB](../charts/modules-zip-memory.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| archive | 🔴 72.3 | 44.2 | 🟢 **16.8** | 52 |
| compress | 🔴 178 | 78.5 | 🟢 **69.5** | 118 |
| decompress | 🔴 126 | 🟢 **45.9** | 53.4 | 81.6 |

<!-- chart: modules-zip-size unit=" KB" title="zip: program size, KB" caption="arm64 Darwin, 2026-12-18" -->
![zip: program size, KB](../charts/modules-zip-size.svg)

| workload | Fledge | Rust | C |
|---|---:|---:|---:|
| archive | 54 | 🔴 775 | 🟢 **34** |
| compress | 53 | 🔴 535 | 🟢 **34** |
| decompress | 53 | 🔴 498 | 🟢 **33** |

<!-- chart: modules-zip-tokens unit="" title="zip: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![zip: source tokens](../charts/modules-zip-tokens.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| archive | 150 | 264 | 🔴 395 | 🟢 **136** |
| compress | 🟢 **47** | 146 | 🔴 403 | 52 |
| decompress | 47 | 103 | 🔴 353 | 🟢 **40** |

<!-- chart: modules-zip-lines unit="" title="zip: source lines" caption="arm64 Darwin, 2026-12-18" -->
![zip: source lines](../charts/modules-zip-lines.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| archive | 17 | 23 | 🔴 37 | 🟢 **13** |
| compress | 7 | 12 | 🔴 37 | 🟢 **5** |
| decompress | 6 | 9 | 🔴 36 | 🟢 **4** |

### sqlite

Median of 5 runs. 🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

<!-- chart: modules-sqlite-time unit=" s" title="sqlite: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![sqlite: run time, s](../charts/modules-sqlite-time.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| insert | 🟢 **0.077** | 🟢 **0.0747** | 0.0782 | 🔴 0.191 |
| lookup | 🟢 **0.489** | 🟢 **0.471** | 🟢 **0.486** | 🔴 0.607 |
| query | 0.197 | 🟢 **0.131** | 🟢 **0.105** | 🔴 0.514 |

<!-- chart: modules-sqlite-memory unit=" MB" title="sqlite: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![sqlite: peak memory, MB](../charts/modules-sqlite-memory.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| insert | 🔴 30.8 | 5.53 | 🟢 **4.84** | 13.6 |
| lookup | 🔴 22 | 🟢 **4.55** | 🟢 **4.36** | 13.6 |
| query | 🔴 140 | 🟢 **5.27** | 🟢 **4.47** | 12.9 |

<!-- chart: modules-sqlite-size unit=" KB" title="sqlite: program size, KB" caption="arm64 Darwin, 2026-12-18" -->
![sqlite: program size, KB](../charts/modules-sqlite-size.svg)

| workload | Fledge | Rust | C |
|---|---:|---:|---:|
| insert | 72 | 🔴 473 | 🟢 **34** |
| lookup | 71 | 🔴 471 | 🟢 **33** |
| query | 71 | 🔴 474 | 🟢 **33** |

<!-- chart: modules-sqlite-tokens unit="" title="sqlite: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![sqlite: source tokens](../charts/modules-sqlite-tokens.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| insert | 178 | 227 | 🔴 387 | 🟢 **137** |
| lookup | 103 | 132 | 🔴 209 | 🟢 **71** |
| query | 133 | 213 | 🔴 240 | 🟢 **94** |

<!-- chart: modules-sqlite-lines unit="" title="sqlite: source lines" caption="arm64 Darwin, 2026-12-18" -->
![sqlite: source lines](../charts/modules-sqlite-lines.svg)

| workload | Fledge | Rust | C | Python |
|---|---:|---:|---:|---:|
| insert | 15 | 18 | 🔴 30 | 🟢 **10** |
| lookup | 11 | 12 | 🔴 20 | 🟢 **6** |
| query | 17 | 17 | 🔴 24 | 🟢 **12** |

### postgres

Median of 5 runs. 🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

<!-- chart: modules-postgres-time unit=" s" title="postgres: run time, s" caption="arm64 Darwin, 2026-12-18" -->
![postgres: run time, s](../charts/modules-postgres-time.svg)

| workload | Fledge | Rust | C |
|---|---:|---:|---:|
| insert | 🟢 **0.363** | 🔴 0.749 | 🟢 **0.365** |
| lookup | 🟢 **0.389** | 🔴 0.766 | 🟢 **0.36** |
| query | 🔴 0.0658 | 🟢 **0.0539** | 🟢 **0.0547** |

<!-- chart: modules-postgres-memory unit=" MB" title="postgres: peak memory, MB" caption="arm64 Darwin, 2026-12-18" -->
![postgres: peak memory, MB](../charts/modules-postgres-memory.svg)

| workload | Fledge | Rust | C |
|---|---:|---:|---:|
| insert | 🔴 7.77 | 🟢 **4.56** | 🟢 **4.27** |
| lookup | 🔴 10.2 | 🟢 **4.47** | 🟢 **4.92** |
| query | 🔴 46.4 | 29.4 | 🟢 **13** |

<!-- chart: modules-postgres-size unit=" KB" title="postgres: program size, KB" caption="arm64 Darwin, 2026-12-18" -->
![postgres: program size, KB](../charts/modules-postgres-size.svg)

| workload | Fledge | Rust | C |
|---|---:|---:|---:|
| insert | 72 | 🔴 1456 | 🟢 **34** |
| lookup | 71 | 🔴 1398 | 🟢 **33** |
| query | 71 | 🔴 1398 | 🟢 **34** |

<!-- chart: modules-postgres-tokens unit="" title="postgres: source tokens" caption="arm64 Darwin, 2026-12-18" -->
![postgres: source tokens](../charts/modules-postgres-tokens.svg)

| workload | Fledge | Rust | C |
|---|---:|---:|---:|
| insert | 🟢 **181** | 235 | 🔴 501 |
| lookup | 🟢 **108** | 161 | 🔴 290 |
| query | 🟢 **136** | 212 | 🔴 331 |

<!-- chart: modules-postgres-lines unit="" title="postgres: source lines" caption="arm64 Darwin, 2026-12-18" -->
![postgres: source lines](../charts/modules-postgres-lines.svg)

| workload | Fledge | Rust | C |
|---|---:|---:|---:|
| insert | 🟢 **13** | 15 | 🔴 38 |
| lookup | 🟢 **11** | 14 | 🔴 27 |
| query | 🟢 **17** | 19 | 🔴 30 |

