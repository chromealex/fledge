# Benchmarks of the standard modules

`python3 bench/run.py --modules [name ...]` builds each workload in Fledge (`build --release`), Rust (well-known
crates, cargo --release) and Python, checks that all print the same, and prints the numbers below.
Machine: Apple M3 Ultra (28 cores), 96 GB, macOS 15.6; rustc 1.9x, Python 3. Load average during the runs 12–14
(other agents were building), so times are medians of 7 runs.

## json

Input: 10.5 MB, an array of 32,000 user records (bench/modules/json/gen.py). `parse`: into dynamic values
(`json.parse`, `serde_json::Value`, `json.load`), then the sum of ages and tags. `read`: straight into structs
(`json.read([User], text)`, `#[derive(Deserialize)]`, dataclasses). `write`: read into structs, write compact JSON.

<!-- chart: json-time unit=" s" title="json: run time" caption="M3 Ultra, macOS 15.6, 2026-12-18" -->
![json: run time](../charts/json-time.svg)

| workload | fledge | rust | python |
|---|---:|---:|---:|
| parse | 🟢 **0.0346** | 0.0709 | 🔴 0.0988 |
| read | 🟢 **0.0248** | 0.031 | 🔴 0.215 |
| write | 0.0526 | 🟢 **0.0401** | 🔴 0.648 |

<!-- chart: json-memory unit=" MB" title="json: peak memory" caption="M3 Ultra, macOS 15.6, 2026-12-18" -->
![json: peak memory](../charts/json-memory.svg)

| workload | fledge | rust | python |
|---|---:|---:|---:|
| parse | 🟢 **67** | 🟢 **68.1** | 🔴 71.8 |
| read | 33.4 | 🟢 **26.3** | 🔴 82.8 |
| write | 77.5 | 🟢 **34.2** | 🔴 125 |

<!-- chart: json-size unit=" KB" title="json: size of the built program" caption="M3 Ultra, macOS 15.6, 2026-12-18" -->
![json: size of the built program](../charts/json-size.svg)

| workload | fledge | rust |
|---|---:|---:|
| parse | 🟢 **72** | 🔴 485 |
| read | 🟢 **90** | 🔴 545 |
| write | 🟢 **107** | 🔴 546 |

<!-- chart: json-tokens unit="" title="json: program size in tokens (o200k)" caption="without comments and blank lines" -->
![json: program size in tokens (o200k)](../charts/json-tokens.svg)

| workload | fledge | rust | python |
|---|---:|---:|---:|
| parse | 🔴 166 | 138 | 🟢 **58** |
| read | 🟢 **144** | 🔴 211 | 165 |
| write | 🟢 **105** | 168 | 🔴 174 |
