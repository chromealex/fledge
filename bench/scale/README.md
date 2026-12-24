# Compiler scale: 10k, 100k and 1M-line programs

The largest hand-written Fledge program is about 3k lines; a game engine such as AIVERSE is about 1M. These
programs are generated, so the compiler can be measured and profiled at that size.

## The programs

`bench/scale/gen.py LINES [OUT] [--lang fdg|c|rs|go] [--plain] [--seed N]` writes a deterministic program of
about LINES lines to `bench/scale/out/<lang>-<size>` (gitignored; made on demand, 1M lines take about 3 s).
`bench/scale/sample` is a 2k-line one, committed to read.

It is shaped like engine code: packages of about 20 modules (`core0/`, `render3/`, `physics1/`, ...), each module
using up to three earlier ones (same package, a neighbour, an early core module), so the call graph is deep and
wide. A module has 3 structs (one holding a struct of a module it uses), two enums (one with payloads), a generic
`Pool[T]` with generic functions and a bound (`largest[T: ord]`), `T?` and `T!` results, a function taking a
function value, a `test`, and 8–22 functions of 8 shapes: loops over arrays, lists of structs, closures with
`map`/`filter`/`count`/`any`, maps and `$`-strings, `match` on enums, generic calls, text and `split`/`sqrt` with
`??`, and state updates. Calls go down into the modules it uses. One module in five starts threads (`parallel
for`, `spawn`, channels, a mutex). `main.fdg` calls every package and prints a checksum.

| size | lines | modules | packages | functions |
| --- | ---: | ---: | ---: | ---: |
| 10k | 🔴 10235 | 24 | 🟢 **2** | about 650 |
| 100k | 🔴 101786 | 242 | 🟢 **13** | about 6600 |
| 1M | 🔴 1002184 | 2421 | 🟢 **122** | about 66000 |

`--plain` (and `--lang c|rs|go`) keeps only the shapes every language has the same way (loops, lists of
structs, state), from the same random sequence, so the Fledge, C, Rust and Go programs have the same modules,
structs and call graph and print the same number (tested at 10k).

`bench/scale/run.py SIZES [--others] [--no-rust] [--lsp] [--runs N]` measures them; run it through
`job --bench`. `tests/scale.sh` checks a 12k-line one in every mode, the errors of many files and the one-unit
rebuild after an edit.

## Results

Apple M3 Ultra, 28 cores, macOS, 24 December 2026, Fledge 1.0.0 (b5d280b6), a quiet machine. Seconds, and in
parentheses the peak memory of the largest process of the compiler. Best of 3, but builds from nothing of Rust, Go
and `build --release`, and builds after one change, are measured once. The 10k row, the table "before and after" and
the LSP table are older (18 December) and were measured on a shared machine.

Two changes came after those times. The memory of `build --release` is that of 0fdbc414, which keeps the C of the
runtime once and not in the text of each unit: before it, 100k took 546 MB and 1M 4.9 GB. And `build` of 1M got about
0.4 s shorter, 4.32 s in a run of the same day (two passes on all threads); the table has the time before.

On 18 December `build` of 1M took 3.5 s. It did get slower: the compiler of that day (8e616cc3) and that of 24 December,
one after the other on the same machine, took 2.75 and 4.83 s. The passes added since, mostly on one thread, take the
difference; release-1.0-rev2/ROADMAP-1.0.md says what is left for 1.1. `build --release` took 160 s then, on a machine
with other work.

### Fledge, by size

`run` is the whole program compiled by Cranelift and run (the program itself takes about 0.1 s at 1M).
`build --release` is C through clang -O3, one unit of about 20 KB of C per process, all cores, cached by the
hash of each unit's text; "one change" is one constant in one module of the middle of the program.

<!-- chart: scale-fledge -->
![scale-fledge](../charts/scale-fledge.svg)

| program | check | run (JIT) | build | build --release (cold) | release, nothing changed | release, one change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10k | 0.045 (39 MB) | 0.054 (49 MB) | 0.23 (53 MB) | 2.74 (102 MB) | 🟢 **0.29** | 🔴 0.36 |
| 100k | 0.169 (247 MB) | 0.382 (273 MB) | 0.451 (282 MB) | 9.33 (261 MB) | 🟢 **0.518** | 🔴 0.649 |
| 1M | 1.73 (1.9 GB) | 4.39 (2.1 GB) | 4.75 (2.2 GB) | 91.3 (2.1 GB) | 🟢 **5.22** | 🔴 5.72 |

Inside the 1M build after one change (`--time`): check 1.7 s, C of all 5438 units 0.67 s, hashes and cache
0.47 s, clang of the one unit changed, link 0.78 s. The rest of the wall time is the process starting and
reading 28 MB of source.

1M lines, before and after this work (same program, same machine; "before" of the release build is the cache
as it was, which kept 1500 of the 5438 units, so a build after one change compiled 3938 again):

<!-- chart: scale-before-after -->
![scale-before-after](../charts/scale-before-after.svg)

| 1M lines | before | after |
| --- | ---: | ---: |
| check | 🔴 64.8 | 🟢 **1.7** |
| run (JIT) | crashed | 5.5 |
| build --release, one change | 🔴 188 | 🟢 **5.5** |

### Fledge and other compilers

The plain program in each language (see above). C: one clang per file on all cores, then one link. Rust: one
crate (as a Fledge program is one unit), cargo with incremental compilation. Go: `go build` with an empty
cache, then again after one change.

<!-- chart: scale-others -->
![scale-others](../charts/scale-others.svg)

| program | compiler | full build | after one change |
| --- | --- | ---: | ---: |
| 100k C (79200 lines) | clang -O0 | 0.951 | – |
| 100k C (79200 lines) | clang -O2 | 1.58 | – |
| 100k Rust (63444 lines) | cargo build debug | 4.84 (931 MB) | 1.12 |
| 100k Rust (63444 lines) | cargo build release | 5.73 (828 MB) | 1.74 |
| 100k Go (94746 lines) | go build | 2.26 (301 MB) | 0.587 |
| 100k Fledge (101250 lines) | check | 0.078 (212 MB) | – |
| 100k Fledge (101250 lines) | build | 0.327 (254 MB) | – |
| 100k Fledge (101250 lines) | build --release | 4.81 (494 MB) | 0.576 |
| 1M C (814776 lines) | clang -O0 | 37.3 | – |
| 1M C (814776 lines) | clang -O2 | 29.2 | – |
| 1M Rust (628830 lines) | cargo build debug | 50.9 (8.2 GB) | 11.0 |
| 1M Rust (628830 lines) | cargo build release | 67.2 (7.3 GB) | 21.4 |
| 1M Go (938935 lines) | go build | 15.6 (750 MB) | 4.14 |
| 1M Fledge (1003395 lines) | check | 0.793 (1.7 GB) | – |
| 1M Fledge (1003395 lines) | build | 3.36 (2.0 GB) | – |
| 1M Fledge (1003395 lines) | build --release | 47.6 (4.4 GB) | 4.21 |

A full `go build` of 1M lines is three times as fast as `fledge build --release`, and C and Go build 100k lines
faster than it. The C program of 1M lines spends most of its time on headers (one file reads up to about 3300 of
them), so -O0 and -O2 differ by chance there; C has no time after one change, because the script has no make file.
The Go and Fledge rows of 1M come from a second run a minute after the C and Rust ones.

### LSP

`fledge lsp` is on claude/editor, not main; measured on a temporary merge of it with this branch. Seconds from
`didOpen` of main.fdg to its diagnostics, from a change to new diagnostics, and of a hover:

<!-- chart: scale-lsp -->
![scale-lsp](../charts/scale-lsp.svg)

| program | open | change | hover |
| --- | ---: | ---: | ---: |
| 10k | 0.051 | 🔴 0.057 | 🟢 **0.018** |
| 100k | 0.37 | 🔴 0.47 | 🟢 **0.22** |
| 1M | 3.94 | 🔴 4.70 | 🟢 **1.92** |

A change runs the whole front end twice (`diagnose`, then `Analysis::new` for hover and completion); one pass
would make it about a check, 1.7 s at 1M.

## What was slow, and what changed

Profiled with `sample` on the 1M program, then each fixed and measured; outputs and error lists are the same
as before (compared on 100k with errors in many files, and in tests/scale.sh).

- **Generics were checked on a clone of the whole checker** (src/check/generic.rs), once per generic function
  and struct: quadratic, 60 of the 65 s at 1M. Now `aside` checks them on the same checker and truncates its
  tables back.
- **Functions are checked on all cores** from 300 functions on (src/check.rs), also in programs with generics:
  each on a copy of the checker; a function that would add a generic instance (or the enum of a `T?`) is
  checked again on the main thread in source order, so instances keep their numbers. About 7% are.
- **Races and effects** (src/check/conc.rs): the fixpoint over all functions became one parallel pass of direct
  effects and a worklist over callers.
- **Threads lowering** (src/conc.rs) copied every function body to look for `spawn`; now a read-only walk, and
  only functions with threads are lowered. **Values** (src/values.rs) scan functions on all cores.
- **Standard-module lookups** (src/inline.rs, used by cgen and clif) scanned the file table for each function;
  now computed once.
- **C units** (src/cgen.rs): every unit carried all type definitions of the program (1M: 5438 units × all
  structs); now each gets the definitions it names, found from its text. The C of all units is made on all
  cores.
- **The C cache** kept 2000 files, fewer than the 5438 units of 1M lines, so every build compiled most units
  again; it now keeps the units of the last build. Hashing and finding units is on all cores.
- **The JIT** placed data more than 2 GB from code at 1M lines and panicked in a relocation; code and data are
  now in one reserved range (`ArenaMemoryProvider`).
- `modules::parallel` took items under one lock (threads waited on each other); now an atomic counter.
- `run` and `build` exit without freeing the program.

`fledge check --time` prints the phases (parse, declarations, functions, generics, races, lift, values).

## What is left

- A cold `build --release` of 1M lines is 160 s of clang -O3 on 5438 units; Go and the C build at -O0 are far
  faster. Larger units for cold builds, or `-O1` for units that did not change since the last build, would cut
  it; not done, as it changes the code each unit gets.
- Memory: 2 GB for a 1M-line check (about 2 KB per line), mostly the AST and the instance tables.
- LSP: one front-end pass per change (above).
