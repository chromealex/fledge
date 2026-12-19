# Review of rev2 against the benchmark tables

What the speed commits of origin/rev2 (2fcab68f, 335 commits on b02aee2) do to our rows, measured by us. The notes in
release-1.0-rev2/HANDOFF-PERF-*.md say themselves that tests and measurements were left for later.

Compared in one run, the versions interleaved in changing order: **main** (590a4c21; no code that rev2 lacks),
**rev2** and **ours** (claude/final-tuning 91b6ba3f). Best of 7 (rows with * best of 13 to 15), Apple M3 Ultra, 19 December
2026, other jobs running (load 16 to 55), so a difference under about 3% means nothing. These are not table numbers.
rev2 does not compile as it is (src/fast.rs uses `HashMap` without importing it); the import was added for the measurement.
Every version printed the same, except the sizes of PNG files.

## Main tables, start-up, shaders, terminal, regex, C calls, PNG (final-tuning)

Seconds, release build unless noted.

| row | what rev2 did | main | rev2 | ours | next |
|---|---|---:|---:|---:|---|
| fib | nothing | 0.375 | 0.379 | 0.378 | open rows stay open |
| sieve, matmul, n-body, collatz, words, sort | nothing | | within 3% of main | within 3% of main | as above |
| trees * | memory budget checked in every allocation (2ba9f289, 42005191) | 0.0285 | 🔴 0.0334 | 0.0275 | do not take the check as it is |
| text * | the same | 0.0889 | 🔴 0.0972 | 0.0791 | the same |
| pipeline | counters in the thread pool (b6af6ab2 and later) | 0.0166 | 0.0172 | 0.0160 | measure again after the merge |
| `run --interpret` fib | limits and profiling tested at every bytecode instruction (6d379843, 3d0ab395, 0e10422f, f114e41a) | 4.32 | 🔴 9.46 | 4.27 | do not take as it is |
| `run --interpret` trees | the same, and the budget | 0.217 | 🔴 0.406 | 0.195 | the same |
| `run --interpret` text / words | the same | 0.222 / 0.404 | 🔴 0.255 / 0.487 | 0.217 / 0.395 | the same |
| hello, `fledge run` / interpreter, ms (median) | nothing | 4.22 / 3.88 | 4.17 / 3.81 | 4.03 / 3.80 | open (LuaJIT 3.03) |
| shader compile blur / mandel / pbr / reduce, ms (median) | nothing | 4.40 / 4.27 / 4.72 / 4.09 | 4.37 / 4.27 / 4.71 / 4.15 | 3.98 / 4.09 / 4.31 / 3.93 | keep ours |
| terminal style * | one string instead of several (4b759a37, fed94282) | 0.153 | 🔴 0.169 | 0.121 | keep ours (C) |
| terminal progress | the bar doubled instead of cell by cell (82b3c4de) | 0.131 | 0.107 | 0.0228 | keep ours (C) |
| regex captures | groups allocated at once (9029ee74) | 0.127 | 0.123 | 0.0686 | keep ours |
| regex ignorecase * | a search without positions by the DFA alone, guards (c32d9c7, 35a5c8b, f8a3d79) | 0.0500 | 🔴 0.0594 | 0.0482 | keep ours |
| regex ips * | the same | 0.118 | 🔴 0.128 | 0.114 | keep ours |
| regex replace | the same | 0.214 | 0.217 | 0.0856 | keep ours |
| C function with a text, 50M | shortcuts for texts of 0 and 1 byte (566a2bcb, f9ab180f, 43530148) | 0.294 | 0.298 | 0.285 | no gain for a 13-byte text; not measured with short ones |
| the same, fast build | the same | 0.788 | 0.756 | 0.395 | keep ours |
| PNG write, 4000 x 3000 | SIMD filters, one copy less (068dc6c, 19563db4, 889ad7ce, 57c8b81d, e8379bfb, afb6704d, 59dbeaf5) | 0.731 | 0.725 | 0.153 | keep ours |
| PNG read / JPEG read | nothing | 0.251 / 0.108 | 0.245 / 0.106 | 0.118 / 0.078 | keep ours |

PNG file sizes: rev2 writes the same files as main, ours are larger: 27.8 → 29.8 MB for a noisy picture (+7%), 22.2 → 29.3 MB
for one with patterns (+32%). The adaptive compression that win-media builds is for this.

The slowdown of trees and text comes from one function: with `tn_charge_alloc` made empty and nothing else changed,
rev2 runs trees in 0.0287 s (main 0.0286) and text in 0.0853 s (main 0.0847; best of 13). merge-rev2 takes the checks out
of every allocation and every bytecode instruction.

The slowdown of regex comes from rev2's regex files: rev2 without the charge but with main's std/regex runs ignorecase in
0.0425 s (main 0.0438, with rev2's files 0.0518) and ips in 0.1165 s (0.1174, 0.1235). That of terminal style is not explained.

Worth taking from rev2 apart from speed: the overflow guards of the capture buffer in std/regex.c (35a5c8b) and of the
image sizes (c50332cc), and the ownership record made before the allocation that may fail (36cca8dc, 6a0d8ce0).

## Image, audio, window, terminal (win-media)

Measured by win-media: main, rev2 and claude/win-media (which includes final-tuning), best of 7, load 25 to 43.

| row | main | rev2 | ours | next |
|---|---:|---:|---:|---|
| image png-write, s / MB of memory | 0.758 / 164 | 0.757 / 164 | 0.155 / 114 | keep ours |
| image png-read, s / MB | 0.294 / 167 | 0.291 / 167 | 0.170 / 47 | keep ours |
| image jpeg-read, s / MB | 0.114 / 110 | 0.113 / 110 | 0.079 / 50 | keep ours |
| image resize, s / MB | 0.169 / 148 | 0.183 / 148 | 0.167 / 99 | open |
| image jpeg-write, s / MB | 0.264 / 120 | 0.280 / 120 | 0.139 / 60 | keep ours |
| terminal style / progress | 0.159 / 0.136 | 0.174 / 0.105 | 0.126 / 0.023 | keep ours |
| window shapes / sprites | 0.262 / 0.763 | 0.262 / 0.771 | 0.263 / 0.764 | same code, open |
| audio tones / mix | 0.182 / 0.422 | 0.166 / 0.446 | 0.173 / 0.431 | same code, the spread is noise; open |

## Memory, sizes, generics, threads, c (win-core)

Measured by win-core: main against rev2, minimum of 7 to 9, machine loaded, unofficial.

| row | main | rev2 | next |
|---|---:|---:|---|
| c text, 100M calls / add, 300M calls, s | 0.573 / 0.256 | 0.576 / 0.256 | nothing to take |
| trees / text / words, s | 0.0280 / 0.0882 / 0.1615 | 🔴 0.0325 / 0.0969 / 0.1662 | limits and profiling out of release builds (same cause as above) |
| generics Stack, s | 0.218 | 0.215 | open (win-core) |
| size of vec / calls / generic / trig, KB | 223 / 206 / 206 / 206 | 🔴 244 / 227 / 227 / 226 | take win-core's link changes, measure after the merge |
| generics search and build time, threads, math, vector, points, jobs | | nothing in rev2's commits, not measured | open |

win-core also recommends the records made before the allocation (36cca8dc, 6a0d8ce0).

## csv (win-data, first part)

Measured by win-data: main, rev2 and claude/win-data 8f1b1eda, best of 5, load 35 to 44, unofficial. Each with its own bench
source (ours reads the stream with the new `for r in q`). rev2's nine csv commits (1340024 to 9edd906) together.

The numbers in the column "ours" are provisional: they were measured with a commit of claude/memory-footprint (4f879829) that has a
memory error and is being corrected. Main and rev2 are not affected.

| row, seconds | main | rev2 | ours | next |
|---|---:|---:|---:|---|
| stream, release / run / interpreter | 0.179 / 0.287 / 0.696 | 0.178 / 0.301 / 🔴 1.142 | 0.205 / 0.263 / 0.599 | keep ours (3.4 MB of memory against 308); release time to be repeated |
| write, the same | 0.124 / 0.332 / 0.477 | 🔴 0.183 / 0.490 / 0.706 | 0.123 / 0.230 / 0.417 | keep ours; its memory (Rust 31 MB, ours 159) is open |
| parse, the same | 0.163 / 0.265 / 0.598 | 0.166 / 0.276 / 🔴 1.016 | 0.160 / 0.264 / 0.583 | keep ours |

rev2 does not compile programs that use std/fs (std/fs.fdg:53, `array(n, "")` with a `long`).

## json, zip, config, crypto, encoding, unicode, random (win-crypto)

Measured by win-crypto: main, claude/merge-rev2 at d460921c and claude/win-crypto; best of 7, load 25 to 53, unofficial.
Differences under about 10% are noise here. rev2 closes none of these rows.

| row, seconds / MB | main | rev2 | ours | best other | next |
|---|---:|---:|---:|---:|---|
| json parse | 0.056 / 68 | 0.057 / 67 | 0.046 / 68 | Bun 0.045 / 61 | nothing from rev2 |
| json read | 0.036 / 34 | 0.036 / 32 | 0.038 / 33 | Rust 0.043 / 26 | memory |
| json write | 0.056 / 78 | 0.057 / 73 | 0.051 / 78 | Rust 0.040 / 34 | open: a new writer on top of rev2's json |
| zip archive | 0.155 / 61 | 0.196 / 61 | 0.145 / 61 | Rust 0.164 / 41, C 0.176 / 14 | memory; rev2's time is noisy, to be repeated |
| zip compress | 0.344 / 146 | 0.349 / 146 | 0.379 / 146 | Bun 0.252 / 129 | open: the time is zlib's; memory |
| zip decompress | 0.034 / 122 | 0.035 / 122 | 0.035 / 122 | C 0.038 / 37 | memory |
| config env | 0.105 / 653 | 0.113 / 653 | 0.023 / 30 (another run) | Bun 0.063 / 103 | keep ours |
| config toml | 0.041 / 64 | 0.042 / 64 | 0.041 / 59 (another run) | Bun 0.046 / 91 | keep ours |

rev2 has no commits in crypto, encoding, unicode and random, and their release times match main's. In the interpreter it needs
16 to 54% more CPU time (json parse 0.263 → 0.394, json write 0.357 → 0.524, random ints 2.108 → 2.491), and release
programs are 20 to 40 KB larger. The interpreter's part is fixed: merge-rev2 took the checks out
of every bytecode instruction (1afaa345). Main after rev2 (0ace8ef5) against main before it (e6402563), interpreter, million
instructions, which do not depend on the load: json parse 3337 → 3283, json read 3000 → 2961, json write 4587 → 4434. Times on a
quiet machine are still to come, unicode, encoding and random too.

## regex and fs (win-data, second part)

Measured by win-data: main b02aee29 (also the main of the csv table), rev2 with two one-line fixes, claude/win-data 8f1b1eda;
best of 5, load 35 to 75, unofficial. Seconds / MB, release. Preliminary: another program used about five cores from
11:22 to 13:46 on 19 December, when these may have been measured; to be measured again.

The numbers in the column "ours" are provisional: they were measured with a commit of claude/memory-footprint (4f879829) that has a
memory error and is being corrected. Main and rev2 are not affected.

| row | main | rev2 | ours | next |
|---|---:|---:|---:|---|
| regex ips * | 0.133 / 207 | 0.150 / 190 | 0.099 / 98 | keep ours |
| regex captures | 0.126 / 130 | 0.128 / 128 | 0.060 / 130 | keep ours; memory open |
| regex replace | 0.217 / 318 | 0.219 / 318 | 0.089 / 318 | keep ours; memory open |
| regex ignorecase * | 0.044 / 119 | 0.054 / 116 | 0.035 / 98 | keep ours |
| fs walk | 0.045 / 5.4 | 0.041 / 5.6 | 0.046 / 5.6 | open: repeat on a quiet machine before deciding; C needs 0.024 |
| fs copy | 7.47 / 7.0 | 6.41 / 7.1 | 7.36 / 7.0 | no conclusion: the same copy took 3.2 to 3.7 s in another run |

\* ours with another bench program too, which counts with the new `regex.count` and `regex.scan` and makes no list.

## Still to come

- The other modules of win-data (sqlite, postgres, http, ...): rev2 does not change their code; that agent reports only rows
  where its compiler or runtime matters.
