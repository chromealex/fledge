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

Apple M-series, 28 cores in use for C units, macOS. Seconds, best of 3 (1M: best of 1), and in parentheses the
peak memory of the compiler. The machine was shared with other agents; the tables marked *preliminary* were
measured outside `job --bench` and will be replaced by its runs.

### Fledge, by size (preliminary)

`run` is the whole program compiled by Cranelift and run (the program itself takes about 0.1 s at 1M).
`build --release` is C through clang -O3, one unit of about 20 KB of C per process, all cores, cached by the
hash of each unit's text; "one change" is one constant in one module of the middle of the program.

<!-- chart: scale-fledge -->
![scale-fledge](../charts/scale-fledge.svg)

| program | check | run (JIT) | build | build --release (cold) | release, nothing changed | release, one change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10k | 0.045 (39 MB) | 0.054 (49 MB) | 0.23 (53 MB) | 2.74 (102 MB) | 🟢 **0.29** | 🔴 0.36 |
| 100k | 0.21 (221 MB) | 0.33 (264 MB) | 0.56 (258 MB) | 38.9 (343 MB) | 🟢 **1.84** | 🔴 2.37 |
| 1M | 1.7 (2.0 GB) | 5.5 (2.0 GB) | 3.5 (2.1 GB) | 160 (2.9 GB) | 🟢 **5.3** | 🔴 5.5 |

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

| program | compiler | full build | after one change |
| --- | --- | ---: | ---: |
| *pending: job --bench run* |  |  |  |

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
