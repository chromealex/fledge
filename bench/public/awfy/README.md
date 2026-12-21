# Are We Fast Yet

[Are We Fast Yet](https://github.com/smarr/are-we-fast-yet) (Marr, Daloze, Mössenböck, DLS 2016): 14 benchmarks
written the same way in every language, using only a "core" language (objects, closures, arrays, strings) and a
small shared library (SOM: Vector, Dictionary, Set, Random) instead of built-in collections. It compares how well
compilers and VMs run the same code, which makes it the main test here for the interpreter.

Macro benchmarks: DeltaBlue (constraint solver), Richards (OS task scheduler), Json (parser), CD (aircraft
collision detection), Havlak (loop finder). Micro: Bounce, List, Mandelbrot, NBody, Permute, Queens, Sieve,
Storage, Towers.

## Source

- https://github.com/smarr/are-we-fast-yet, commit `8443f811988b9d8774c5c164abb939cf4a8135b6` (2026-12-15), cloned
  to `upstream/` (not in git). The C++, C#, Java, JavaScript, Python, Ruby and Lua implementations are copied to
  `programs/` unchanged (without their lint and build scripts).
- Licences (`LICENSE`, the suite's LICENSE.md): Richards and DeltaBlue derive from Mario Wolczko's Smalltalk
  sources (Sun licence, see LICENSE); the Benchmarks Game parts are revised BSD; the rest is MIT (the SOM
  benchmarks, Copyright (c) 2001-2021 their authors).

## Porting rules and the Fledge ports

The suite's rules (docs/guidelines.md, docs/core-language.md): as identical as possible between languages,
idiomatic, no built-in hash tables, stacks or queues (the SOM library instead), no `break`/`continue` outside
collection helpers, closures where the others use them, same work. The ports in `fdg/` follow the Python and Java
versions class by class and method by method:

- `som.fdg` (Vector, Random) and `som_collections.fdg` (Dictionary, IdentityDictionary, Set, IdentitySet): the SOM
  library. Fledge has no methods, so `v.append(x)` is `som.append(v, x)`.
- Classes are structs with functions; class hierarchies (DeltaBlue's constraints, Json's values, Richards' task
  records) are enums with payloads and `match`, or fields of function type (Richards' task functions).
- Fledge has no object identity: where the suite compares objects by identity (IdentityDictionary, IdentitySet,
  Vector.remove), the objects carry an id (a unique counter, or a name that is already unique) and that is compared.
- Closures copy the variables they read, as Java's lambdas; like the Java version, a closure that must change a
  variable uses a one-item box. An inline Fledge function is one expression, so a lambda with several statements
  calls a named function.
- Exceptions of the originals (failed checks, "not implemented") print a message and exit with status 1; Json's
  ParseException is a Fledge error (`T!E`) passed up with `?`.
- NBody keeps the first body's velocity in local variables while it visits the remaining bodies.
  It checks the fixed body count before each step and writes that velocity back after the last pair. The pair order and the energy checks are unchanged.
- Richards moves existing optional links between packet queues and tasks. It still walks
  each queue to its tail and checks the same message and hold counts.
- CD keeps the optional link to the current node as the parent during insertion.
  It avoids wrapping the same node again at every level of the tree.
- List stores each element's value and next link together in one enum variant. The other variant marks the end.
  The length comparison still follows both lists one link at a time. The length and sum use separate recursive calls.
- Permute passes the same array to each recursive call. Each frame computes the last index once.
  A full traversal visits 8,660 calls, executes 10,078 swaps and checks 5,040 permutations.
- Mandelbrot uses the escape bit as its loop flag. Each pixel still runs up to 50 steps.
  The port packs eight bits per byte and pads the last byte of each row.
- Queens creates its benchmark object inside each inner iteration. The four arrays are still allocated for each
  of the ten searches. The search reads the three availability arrays through local references.
  It tests the row and both diagonals in the same order. The object and its arrays can be reclaimed as soon as the count and checksum are checked.
- Towers passes the optional disk link from pop to push. The same link moves between piles.
  Each move still detaches the disk, checks its size, links it to the new pile and increments the count.
- Each benchmark is its own program with the suite's harness (run.py): `<name>.fdg ITERATIONS INNER` runs
  `inner_benchmark_loop(INNER)` ITERATIONS times, checking each result, and prints `<Name>: ok`.

## Columns

Compiled: Fledge `build --release --native` and `build`; C++ as the suite's build.sh (`clang++ -O3 -flto
-ffp-contract=off -std=c++17`, `-march=native` as `-mcpu=native`); Java (OpenJDK 27); C# (.NET 10, `dotnet build -c
Release`; the suite uses .NET 11). Interpreters and JITs: Fledge `run --interpret` and `run` (JIT); Node.js, Bun;
CPython 3.10, PyPy 3; Ruby 4.0 with YJIT; Lua 5.5 and LuaJIT 2.1. Not run: Crystal, SOM, SOMns, Smalltalk (not
installed).

Sizes: the inner iterations of the suite's rebench.conf; compiled languages run 10 outer iterations (the suite's
count for slower VMs), interpreters 1. Every implementation checks its own results; `bench.py verify` runs all of
them, and `tests/public.sh` runs every Fledge port with a small size in all four modes.

All 14 tasks now use native ARM64 Ruby with YJIT.
Ruby 4 defines a built-in Set. For Havlak, the Ruby process loads [som_set.rb](som_set.rb) before
the harness so the suite can define its own Set with Vector storage. The measured command includes
this setup and the original result checks.

## Results

The December 21 results use interleaved rounds. Each round visits every remaining program once.
The order reverses in the next round. Compiled programs and interpreters use different input sizes.

- [Bounce](bounce-vm-all-21dec.jsonl) and [Sieve](sieve-vm-all-21dec.jsonl) used `9aca684c`.
  Bounce reads each velocity once. A ball starts inside the box, so crossing a wall reverses
  the corresponding velocity. Sieve uses the same port with the new interpreter array loops.
  Both groups ran under load. Run `python3 bench/public/awfy/bench.py measure --interleave 5 Sieve Bounce`
  to repeat these comparisons. The interpreter changes are in `f61682a1`. The compiler reports its base revision `fee37830`.
- [Sieve](sieve-all-21dec.jsonl) uses zero-based flag positions and a 64-bit index for multiples.
  All 11,069 marks are made in the original order. Both groups ran under load on `135c8b7a`.
  Run `python3 bench/public/awfy/bench.py measure --interleave 5 Sieve` to repeat it.
- [CD](cd-all-21dec.jsonl) used the release backend with per-iteration cleanup (commit `8d787f04`).
  The compiler was built from the patch on `59c50b02` and reports that base revision.
  All ports used the same inputs as before. Both groups ran under load for up to five
  interleaved rounds. Run `python3 bench/public/awfy/bench.py measure --interleave 5 CD` to repeat it.
- [Mandelbrot](mandelbrot-all-21dec.jsonl) used the escape bit port with compiler `413db53a`.
  Both groups ran under load for up to five interleaved rounds. Each launch records
  elapsed time, process CPU time and peak memory.
  Run `python3 bench/public/awfy/bench.py measure --interleave 5 Mandelbrot` to repeat it.
- [Queens](queens-all-21dec.jsonl) used up to six rounds for both groups at `03ab0c37`.
  The binary reports `73c00a96e2` because it was built before committing the compiler change.
  Each launch records elapsed time, process CPU time and peak memory. Other applications
  ran during the measurement. Run `python3 bench/public/awfy/bench.py measure --interleave 6 Queens` to repeat it.
- [Towers](towers-cpu-21dec.jsonl), [List](list-cpu-21dec.jsonl),
  [DeltaBlue](deltablue-cpu-21dec.jsonl) and [Json](json-cpu-21dec.jsonl)
  used six rounds for compiled programs. Their interpreter results keep the original dates.
  [Richards](richards-cpu-21dec.jsonl) and [NBody](nbody-cpu-21dec.jsonl) used up to five rounds in both groups.
  The compiler and ports are at `5167f77c`. The binary was built before committing the changes
  and reports `2c06d1e488`. These logs include user plus system CPU time for each launch.
  The machine was also running other applications.
- [List](list-moves-21dec.jsonl), [Towers](towers-moves-21dec.jsonl),
  [Bounce](bounce-moves-21dec.jsonl) and [Permute](permute-moves-21dec.jsonl)
  used the compiler sources and ports at `be2dd02b`. The binary was built before committing
  the changes and reports the previous revision `e9280ec8`. The VM combines adjacent moves
  and can read a payload after checking its tag. Bounce keeps its coordinates in local variables.
  The harness took three samples for Python on Permute because each took over three seconds.
  It took five samples for each other combination. Other processes were compiling code during this series.
- [List](list-tag-21dec.jsonl), [CD](cd-tag-21dec.jsonl), [Towers](towers-tag-21dec.jsonl)
  and [Bounce](bounce-tag-21dec.jsonl) used the compiler sources and ports at `355cedea`.
  The VM reads the tag and branches in one instruction for matches with two explicit variants.
- [List](list-21dec.jsonl), [Permute](permute-21dec.jsonl), [Towers](towers-21dec.jsonl)
  and [Bounce](bounce-21dec.jsonl) used the compiler sources and ports at `b30cd3e9`.
- [Queens](queens-21dec.jsonl), [Mandelbrot](mandelbrot-21dec.jsonl), [Sieve](sieve-21dec.jsonl), [NBody](nbody-21dec.jsonl).
  These runs used the compiler from `0c16caaf` with the ports from `4763811b` and `b787d8b3`.

The harness checks every launch. The charts take the best time and memory separately.
The website also shows the median and range of each program's run times.
Background activity can affect close results.

The December 20 runs of [Bounce](bounce-20dec.jsonl), [Mandelbrot](mandelbrot-20dec.jsonl),
[NBody](nbody-20dec.jsonl), [Permute](permute-20dec.jsonl), [Queens](queens-20dec.jsonl)
and [Sieve](sieve-20dec.jsonl) include the time and peak memory of every launch.
The tables take each minimum separately. These six tasks used the compiler from `aa1133b3`,
the steady clock and the same 14 implementations for every task. Other applications were active on the machine.
The first diagnostic series of [Queens](queens-load-20dec.jsonl), [Permute](permute-load-20dec.jsonl),
[Bounce](bounce-load-20dec.jsonl), [Mandelbrot](mandelbrot-load-20dec.jsonl),
[NBody](nbody-load-20dec.jsonl) and [Sieve](sieve-load-20dec.jsonl) ran under heavy load.
The December 20 figures use the entire second series. A large external build restarted during the second group.
Treat small differences with caution. No samples were pooled across series.

The 20 December runs of [Towers](towers-20dec.jsonl) and [List](list-20dec.jsonl) include each
individual sample. The VM runs two-variant match statements directly in bytecode from `8a835b3d`.
The compiler used for these two runs was built at `2845b4ea`.

<!-- results -->

**Measured under load.** Other jobs ran on this machine. See the last table for load averages. Repeat on an idle machine.

### compiled: run time, seconds

<!-- chart: public-awfy-compiled-time unit=" s" title="Are We Fast Yet, compiled: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-20 to 2026-12-21, load 6-50, best of 3–6, measured under load" -->
![Are We Fast Yet, compiled: run time, seconds](../../charts/public-awfy-compiled-time.svg)

| | Fledge release | Fledge fast | C++ | Java | C# |
|---|---:|---:|---:|---:|---:|
| DeltaBlue 10 x 12000 | 🟢 **0.124** | 0.192 | 0.172 | 0.235 | 🔴 0.402 |
| Richards 10 x 100 | 🟢 **0.445** | 🔴 0.853 | 0.643 | 0.562 | 0.792 |
| Json 10 x 100 | 🟢 **0.301** | 🔴 0.677 | 0.321 | 0.595 | 0.559 |
| CD 10 x 250 | 🟢 **0.257** | 0.619 | 0.313 | 0.36 | 🔴 0.651 |
| Havlak 10 x 1500 | 🟢 **0.503** | 0.723 | 1.2 | 0.572 | 🔴 1.44 |
| Bounce 10 x 1500 | 0.0994 | 0.214 | 🟢 **0.0884** | 0.131 | 🔴 0.253 |
| List 10 x 1500 | 0.179 | 0.404 | 🟢 **0.168** | 0.238 | 🔴 0.461 |
| Mandelbrot 10 x 500 | 🟢 **0.374** | 0.425 | 🟢 **0.372** | 🔴 0.443 | 0.418 |
| NBody 10 x 250000 | 0.0721 | 0.101 | 🟢 **0.0595** | 0.153 | 🔴 0.418 |
| Permute 10 x 1000 | 🟢 **0.194** | 0.294 | 🟢 **0.199** | 0.358 | 🔴 0.403 |
| Queens 10 x 1000 | 🟢 **0.113** | 0.191 | 🟢 **0.111** | 0.267 | 🔴 0.378 |
| Sieve 10 x 3000 | 🟢 **0.177** | 0.245 | 0.27 | 🔴 0.296 | 🔴 0.299 |
| Storage 10 x 1000 | 🟢 **0.252** | 0.752 | 🔴 3.51 | 0.633 | 0.699 |
| Towers 10 x 600 | 0.128 | 0.317 | 🟢 **0.0984** | 0.18 | 🔴 0.4 |

### compiled: peak memory, MB

<!-- chart: public-awfy-compiled-memory unit=" MB" title="Are We Fast Yet, compiled: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-20 to 2026-12-21, load 6-50, best of 3–6, measured under load" -->
![Are We Fast Yet, compiled: peak memory, MB](../../charts/public-awfy-compiled-memory.svg)

| | Fledge release | Fledge fast | C++ | Java | C# |
|---|---:|---:|---:|---:|---:|
| DeltaBlue 10 x 12000 | 44.53125 | 44.828125 | 🟢 **25.90625** | 🔴 157.796875 | 64.953125 |
| Richards 10 x 100 | 🟢 **1.265625** | 🟢 **1.265625** | 1.8125 | 🔴 47.984375 | 39.25 |
| Json 10 x 100 | 🟢 **1.765625** | 🟢 **1.75** | 7.09375 | 🔴 449.4375 | 48.90625 |
| CD 10 x 250 | 🟢 **3.765625** | 🔴 191.546875 | 9.75 | 184.65625 | 45.9375 |
| Havlak 10 x 1500 | 397.6 | 377.7 | 🟢 **38.1** | 🔴 552.9 | 68.2 |
| Bounce 10 x 1500 | 🟢 **1.265625** | 🟢 **1.265625** | 🟢 **1.25** | 🔴 66.34375 | 43.765625 |
| List 10 x 1500 | 🟢 **1.265625** | 🟢 **1.265625** | 1.890625 | 🔴 45.453125 | 44.0625 |
| Mandelbrot 10 x 500 | 🟢 **1.265625** | 🟢 **1.265625** | 🟢 **1.25** | 🔴 37.984375 | 36.671875 |
| NBody 10 x 250000 | 🟢 **1.265625** | 🟢 **1.265625** | 🟢 **1.265625** | 🔴 41.84375 | 36.15625 |
| Permute 10 x 1000 | 🟢 **1.75** | 🟢 **1.75** | 2.09375 | 🔴 40.359375 | 38.03125 |
| Queens 10 x 1000 | 🟢 **1.265625** | 🟢 **1.265625** | 1.71875 | 🔴 54.546875 | 46.171875 |
| Sieve 10 x 3000 | 1.765625 | 1.796875 | 🟢 **1.25** | 🔴 88.0625 | 44.5625 |
| Storage 10 x 1000 | 🟢 **1.7** | 🟢 **1.7** | 8.1 | 🔴 249.3 | 46.1 |
| Towers 10 x 600 | 4.046875 | 4.046875 | 🟢 **1.71875** | 🔴 42.640625 | 39.0625 |

### interpreters: run time, seconds

<!-- chart: public-awfy-interp-time unit=" s" title="Are We Fast Yet, interpreters: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-20 to 2026-12-21, load 6-50, best of 3–6, measured under load" -->
![Are We Fast Yet, interpreters: run time, seconds](../../charts/public-awfy-interp-time.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| DeltaBlue 1 x 12000 | 0.393 | 🟢 **0.0363** | 0.09 | 0.0681 | 🔴 0.765 | 0.191 | 0.209 | 0.431 | 0.23 |
| Richards 1 x 100 | 1.82 | 🟢 **0.0958** | 0.132 | 🟢 **0.0971** | 🔴 5.42 | 0.189 | 0.86 | 2.69 | 0.543 |
| Json 1 x 100 | 0.401 | 0.131 | 0.0764 | 🟢 **0.0508** | 🔴 1.11 | 0.334 | 0.378 | 0.656 | 0.111 |
| CD 1 x 250 | 1.02 | 0.0909 | 0.114 | 🟢 **0.0864** | 🔴 2.78 | 0.601 | 0.587 | 1.51 | 0.43 |
| Havlak 1 x 1500 | 1.24 | 🟢 **0.122** | 0.152 | 0.142 | 🔴 5.06 | 0.59 | 0.924 | 3.39 | 1.51 |
| Bounce 1 x 1500 | 0.193 | 🟢 **0.0301** | 0.065 | 0.0422 | 🔴 1.82 | 0.0601 | 0.193 | 0.702 | 0.0989 |
| List 1 x 1500 | 0.373 | 🟢 **0.0575** | 0.105 | 0.0728 | 🔴 1.57 | 0.314 | 0.204 | 0.685 | 0.0967 |
| Mandelbrot 1 x 500 | 0.199 | 🟢 **0.0538** | 0.107 | 0.0765 | 🔴 1.21 | 0.11 | 1.02 | 0.377 | 0.056 |
| NBody 1 x 250000 | 0.162 | 🟢 **0.0194** | 0.0568 | 0.0431 | 🔴 1.54 | 0.0924 | 0.523 | 0.62 | 0.0297 |
| Permute 1 x 1000 | 0.311 | 0.0474 | 0.11 | 0.0775 | 🔴 3.47 | 0.212 | 0.415 | 0.987 | 🟢 **0.0456** |
| Queens 1 x 1000 | 0.126 | 🟢 **0.0367** | 0.117 | 0.0744 | 🔴 1.58 | 0.144 | 0.334 | 0.68 | 0.0532 |
| Sieve 1 x 3000 | 0.0345 | 🟢 **0.0323** | 0.089 | 0.0728 | 🔴 1.92 | 0.0922 | 0.643 | 0.657 | 0.0524 |
| Storage 1 x 1000 | 0.475 | 🟢 **0.12** | 0.157 | 0.13 | 🔴 2.15 | 0.48 | 0.67 | 1.6 | 0.495 |
| Towers 1 x 600 | 0.301 | 0.0556 | 0.115 | 🟢 **0.0543** | 🔴 1.96 | 0.197 | 0.312 | 0.77 | 🟢 **0.0537** |

### interpreters: peak memory, MB

<!-- chart: public-awfy-interp-memory unit=" MB" title="Are We Fast Yet, interpreters: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-20 to 2026-12-21, load 6-50, best of 3–6, measured under load" -->
![Are We Fast Yet, interpreters: peak memory, MB](../../charts/public-awfy-interp-memory.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| DeltaBlue 1 x 12000 | 37.2 | 43.4 | 🔴 81.8 | 69.2 | 🟢 **28.2** | 61.9 | 🟢 **27.5** | 42.9 | 36 |
| Richards 1 x 100 | 7.5625 | 14.75 | 🔴 45.46875 | 36.890625 | 9.234375 | 34.453125 | 16.59375 | 🟢 **2.078125** | 2.71875 |
| Json 1 x 100 | 8.9 | 17.4 | 52.8 | 67 | 10.8 | 🔴 71.4 | 19.1 | 14.1 | 🟢 **6** |
| CD 1 x 250 | 153.1875 | 🔴 181.375 | 67.5625 | 57.484375 | 17.65625 | 77.390625 | 20.375 | 21.65625 | 🟢 **9.03125** |
| Havlak 1 x 1500 | 🔴 307.1 | 🔴 305.7 | 134.8 | 109.4 | 🟢 **44.9** | 134.5 | 50.2 | 79.1 | 70.3 |
| Bounce 1 x 1500 | 7.234375 | 9.25 | 🔴 44.078125 | 40.28125 | 9.25 | 33 | 17.21875 | 3 | 🟢 **2.140625** |
| List 1 x 1500 | 6.609375 | 8.75 | 🔴 43.140625 | 33.9375 | 9.015625 | 40.484375 | 15.609375 | 2.25 | 🟢 **1.8125** |
| Mandelbrot 1 x 500 | 6.59375 | 8.78125 | 🔴 42.703125 | 31.203125 | 9.28125 | 32.34375 | 15.890625 | 🟢 **1.484375** | 1.75 |
| NBody 1 x 250000 | 6.734375 | 8.953125 | 🔴 42.921875 | 🔴 43.1875 | 8.984375 | 32.484375 | 14.59375 | 🟢 **1.5** | 1.734375 |
| Permute 1 x 1000 | 6.40625 | 8.578125 | 🔴 41.1875 | 31.625 | 9.6875 | 39 | 16.5 | 2.296875 | 🟢 **1.875** |
| Queens 1 x 1000 | 6.671875 | 8.796875 | 🔴 45.203125 | 37.859375 | 9.1875 | 34.421875 | 16.359375 | 2.28125 | 🟢 **1.859375** |
| Sieve 1 x 3000 | 6.578125 | 8.515625 | 43.296875 | 46.8125 | 10.171875 | 34.859375 | 🔴 119.4375 | 6.140625 | 🟢 **3.234375** |
| Storage 1 x 1000 | 7.7 | 9.8 | 58.3 | 54.7 | 9.5 | 🔴 146.4 | 17.1 | 22.5 | 🟢 **4.3** |
| Towers 1 x 600 | 6.84375 | 8.734375 | 🔴 42.34375 | 34.328125 | 8.953125 | 39.1875 | 16.84375 | 2.078125 | 🟢 **2.015625** |

### System load during the runs

| task | started | load before | load after |
|---|---|---:|---:|
| DeltaBlue compiled | 2026-12-21 02:56 | 19.0 | 19.4 |
| DeltaBlue interp | 2026-12-20 22:21 | 🟢 **10.1** | 🔴 12.1 |
| Richards compiled | 2026-12-21 03:18 | 🔴 14.5 | 🟢 **12.9** |
| Richards interp | 2026-12-21 03:18 | 🔴 14.5 | 🟢 **12.9** |
| Json compiled | 2026-12-21 02:56 | 19.4 | 19.5 |
| Json interp | 2026-12-20 22:21 | 🔴 11.2 | 🟢 **10.1** |
| CD compiled | 2026-12-21 11:13 | 🔴 38.3 | 🟢 **21.6** |
| CD interp | 2026-12-21 11:13 | 🔴 38.3 | 🟢 **21.6** |
| Havlak compiled | 2026-12-20 22:28 | 🔴 18.8 | 🟢 **15.5** |
| Havlak interp | 2026-12-20 22:28 | 🔴 18.8 | 🟢 **15.5** |
| Bounce compiled | 2026-12-21 12:00 | 🟢 **6.1** | 🔴 6.6 |
| Bounce interp | 2026-12-21 12:00 | 🟢 **6.1** | 🔴 6.6 |
| List compiled | 2026-12-21 02:56 | 19.2 | 19.0 |
| List interp | 2026-12-21 02:15 | 🟢 **22.5** | 🔴 25.8 |
| Mandelbrot compiled | 2026-12-21 10:07 | 50.2 | 49.2 |
| Mandelbrot interp | 2026-12-21 10:07 | 50.2 | 49.2 |
| NBody compiled | 2026-12-21 03:07 | 🔴 12.0 | 🟢 **8.6** |
| NBody interp | 2026-12-21 03:07 | 🔴 12.0 | 🟢 **8.6** |
| Permute compiled | 2026-12-21 02:17 | 🟢 **26.4** | 🔴 31.1 |
| Permute interp | 2026-12-21 02:17 | 🟢 **26.4** | 🔴 31.1 |
| Queens compiled | 2026-12-21 07:34 | 46.3 | 45.4 |
| Queens interp | 2026-12-21 07:34 | 46.3 | 45.4 |
| Sieve compiled | 2026-12-21 11:59 | 🟢 **5.7** | 🔴 6.1 |
| Sieve interp | 2026-12-21 11:59 | 🟢 **5.7** | 🔴 6.1 |
| Storage compiled | 2026-12-20 21:38 | 🔴 14.8 | 🟢 **13.2** |
| Storage interp | 2026-12-20 21:38 | 🔴 14.8 | 🟢 **13.2** |
| Towers compiled | 2026-12-21 02:56 | 19.6 | 19.2 |
| Towers interp | 2026-12-21 02:16 | 🔴 25.8 | 🟢 **24.6** |

<!-- /results -->
