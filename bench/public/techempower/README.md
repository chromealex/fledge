# TechEmpower Framework Benchmarks, test types run locally

The six test types of the [TechEmpower Framework Benchmarks](https://github.com/TechEmpower/FrameworkBenchmarks)
(TFB): **json** (serialize `{"message":"Hello, World!"}`), **plaintext** (`Hello, World!` with 16 pipelined requests
per connection), **db** (one random row of `World`), **queries** (20 rows), **fortunes** (all rows of `Fortune` plus
one, sorted, HTML-escaped into a page), **updates** (20 rows read, changed and written back).

Nothing here was submitted to TechEmpower, and the numbers are not comparable with their rounds: one Mac runs the
database, the server and the load generator together, with one concurrency level per test.

## Source

- https://github.com/TechEmpower/FrameworkBenchmarks, commit `57d92fbec6f8fd7431bc77326dd0484e60c96e20`
  (2026-03-23), sparse checkout in `upstream/` (not in git): the test rules (`toolset/test_types`), wrk scripts
  (`toolset/wrk`), database setup (`toolset/databases/postgres`) and the entries below. The two files that a run needs, `pipeline.lua` and
  `create-postgres.sql`, are copied unchanged to `suite/`.
- Licence: BSD-3-Clause, Copyright (c) 2021 TechEmpower, Inc. (`LICENSE`); each entry is under its authors'
  terms (axum and may-minihttp: their crates under MIT/Apache-2.0).

## Servers

- **Fledge**: `fdg/server.fdg`, the http, postgres and html modules; `build --release --native` and `build`.
  Queries use prepared statements, updates one `UPDATE ... CASE` statement (as may-minihttp does), a pool of
  56 connections (`postgres.open_pool`, as axum's).
- **axum** (Rust, tokio and hyper; the suite's most-used Rust framework): `programs/axum`, unchanged, as its
  `benchmark_config.json` runs it: the `axum` binary for json and plaintext, `axum-pg` (tokio-postgres) for the
  database tests, with `POSTGRES_URL` and its Dockerfile's pool size 56; port 8000; queries as `?q=`.
- **may-minihttp** (Rust, stackful coroutines; among the fastest entries in recent rounds): `programs/may-minihttp`,
  unchanged except its database host and listening address. It builds, but panics at start on macOS arm64 (in
  its coroutine library: generator 0.8.5, `yield_.rs:127`, from may_postgres' connection), so it is not measured;
  `bench.py may` builds and starts it.
- Not run: the C entries (h2o needs Linux io_uring, BPF and libnuma; lwan builds only partly on macOS), and entries in interpreted
  languages (they need framework installs through pip/npm/composer). Fledge's interpreter cannot run a server
  (the http module calls a Fledge function from C threads), so there is no interpreter table.

## Setup

- `tools/pg.sh start`: a private PostgreSQL 17 (Homebrew) in `target/public-techempower/pg`, port 54330, with the
  suite's `postgresql.conf` settings that apply to version 17 and the suite's `create-postgres.sql` (without the
  pg_stat_statements extension). `tools/pg.sh stop` stops it.
- `bench.py verify`: builds the servers and checks each test's answer (status, content type, JSON shape and counts,
  `queries` bounds 1..500, fortunes escaping, sort order and the added row, Date and Server headers).
- `bench.py measure [RUNS]`: wrk with the suite's headers, 8 threads, 10 s per run, a primer run first, best of
  RUNS; 256 connections (plaintext 1024 with 16 pipelined requests). Servers use all cores.

## Results

<!-- results -->

### requests per second

<!-- chart: public-techempower-rps unit=" req/s" title="TechEmpower test types, local run: requests per second" caption="M3 Ultra, 2026-12-21, wrk 10 s, best of 3, load 6.3-6.8" -->
![TechEmpower test types, local run: requests per second](../../charts/public-techempower-rps.svg)

<!-- higher is better -->
| test | Fledge release | Fledge fast | axum (Rust) |
|---|---:|---:|---:|
| json | 🟢 **126,007** | 🟢 **126,104** | 🔴 119,290 |
| plaintext | 🟢 **1,785,062** | 🟢 **1,792,509** | 🔴 861,998 |
| db | 🔴 64,254 | 🔴 64,652 | 🟢 **99,269** |
| queries | 🔴 5,349 | 🔴 5,382 | 🟢 **7,164** |
| fortunes | 🔴 62,900 | 🔴 63,255 | 🟢 **83,143** |
| updates | 🔴 5,001 | 🔴 5,053 | 🟢 **5,390** |

### server memory

| | Fledge release | Fledge fast | axum (Rust) |
|---|---:|---:|---:|
| memory after the tests, MB (largest server) | 🟢 **36.4** | 🟢 **36.7** | 🔴 45.1 |

No non-2xx answers during the runs.

System load: 6.3 before, 6.8 after.

<!-- /results -->
