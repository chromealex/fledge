# String interning experiments

Run these commands from the repository root on macOS. The build needs a release compiler and its Rust library.

~~~sh
job cargo build --release --offline
job python3 bench/intern/run.py build
job --bench python3 bench/intern/run.py run
~~~

Each pair runs the same data in a new process. The order alternates. The first pair warms the executables and
does not enter the medians. CPU time includes the child and the time command. Peak RSS comes from
"maximum resident set size" in macOS /usr/bin/time -l. Divide bytes by 1024 for KiB. Report each median
independently over eleven pairs. The printed count must match on every run. Each program checks the bytes
of every name against the source.

Each input holds 300,000 names of equal length. The repeated set cycles through eight names. The unique set
uses numbered names with no repeats. The trial cache has 64 slots indexed by the last byte. The repeated set
fits without collisions. The unique set replaces entries frequently. Every hit requires an exact match.
These are favorable and unfavorable cases for sharing, not an estimate of name frequencies in real data.

* Identifiers and plain string literals use the compiler's lexer. Run one change at a time. The trial lexer
  stores the selected token kind in Arc<str> with a table local to the lex. Literal decoding still precedes
  lookup. The comparison ends after lexing and dropping the tokens. It does not measure changes to the parser.
  Cranelift already shares equal constant strings across a module.
* JSON reads an array of single-key objects. Keep the keys, consume each numeric value and check every key.
  The trial adds a table to each reader. Escaped keys still take the normal decoding path.
* CSV reads one wide header. There is no separate header API. Try sharing unescaped fields in the first row
  only. The table lives for the row and holds no entries after it returns.

The script builds the variants under target/intern. It copies the compiler sources there to keep standard
modules on the same C calling path as the original compiler. A user module would copy the whole input at
each call to an external C string function. No application uses the trial caches.

## Trial on 20 December 2026

Fledge 5693b596, Apple M3 Ultra, macOS arm64. Eleven pairs after warm-up.
Other applications used the machine. Repeat on the release commit on an idle machine.
The times are CPU milliseconds. Peak resident memory is in KiB.

| Input | CPU before | CPU with sharing | Peak before | Peak with sharing |
|---|---:|---:|---:|---:|
| Identifiers, repeated | 34.39 | 19.17 | 46,224 | 36,432 |
| Identifiers, unique | 33.23 | 36.42 | 46,176 | 50,944 |
| Literals, repeated | 48.06 | 49.04 | 46,880 | 37,568 |
| Literals, unique | 49.14 | 66.44 | 46,864 | 51,712 |
| JSON, repeated | 24.11 | 23.40 | 22,736 | 14,608 |
| JSON, unique | 23.64 | 31.24 | 22,800 | 31,616 |
| CSV, repeated | 17.97 | 18.68 | 21,008 | 12,816 |
| CSV, unique | 17.52 | 24.71 | 20,944 | 29,760 |

Sharing repeated identifiers cut CPU time by 44%. Every repeated input needed less memory.
Every unique input cost both CPU and memory. Keep the trial caches out of the default builds.
