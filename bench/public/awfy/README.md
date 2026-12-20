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
- Each benchmark is its own program with the suite's harness (run.py): `<name>.fdg ITERATIONS INNER` runs
  `inner_benchmark_loop(INNER)` ITERATIONS times, checking each result, and prints `<Name>: ok`.

## Columns

Compiled: Fledge `build --release --native` and `build`; C++ as the suite's build.sh (`clang++ -O3 -flto
-ffp-contract=off -std=c++17`, `-march=native` as `-mcpu=native`); Java (OpenJDK 27); C# (.NET 10, `dotnet build -c
Release`; the suite uses .NET 11). Interpreters and JITs: Fledge `run --interpret` and `run` (JIT); Node.js, Bun;
CPython 3.10, PyPy 3; Ruby 3.4 with YJIT; Lua 5.5 and LuaJIT 2.1. Not run: Crystal, SOM, SOMns, Smalltalk (not
installed).

Sizes: the inner iterations of the suite's rebench.conf; compiled languages run 10 outer iterations (the suite's
count for slower VMs), interpreters 1. Every implementation checks its own results; `bench.py verify` runs all of
them, and `tests/public.sh` runs every Fledge port with a small size in all four modes.

## Results

<!-- results -->

**Measured under load** (other jobs ran on the machine; load average in the last table): to be re-measured on an idle machine. Earlier runs on December 18 may be off by 50 to 120 ms. See [the clock of macOS](../../README.md#the-clock-of-macos).

### compiled: run time, seconds

<!-- chart: public-awfy-compiled-time unit=" s" title="Are We Fast Yet, compiled: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-20, load 13-28, best of 5, measured under load" -->
![Are We Fast Yet, compiled: run time, seconds](../../charts/public-awfy-compiled-time.svg)

| | Fledge release | Fledge fast | C++ | Java | C# |
|---|---:|---:|---:|---:|---:|
| DeltaBlue 10 x 12000 | 🟢 **0.142** | 0.212 | 0.164 | 0.214 | 🔴 0.388 |
| Richards 10 x 100 | 0.9 | 🔴 1.49 | 0.639 | 🟢 **0.55** | 0.79 |
| Json 10 x 100 | 🟢 **0.254** | 0.512 | 0.312 | 🔴 0.552 | 🔴 0.538 |
| CD 10 x 250 | 0.604 | 🔴 0.802 | 🟢 **0.3** | 0.343 | 0.647 |
| Havlak 10 x 1500 | 0.828 | 1.14 | 1.16 | 🟢 **0.507** | 🔴 1.36 |
| Bounce 10 x 1500 | 0.1 | 🔴 0.286 | 🟢 **0.0898** | 0.128 | 0.26 |
| List 10 x 1500 | 0.306 | 🔴 0.838 | 🟢 **0.16** | 0.225 | 0.457 |
| Mandelbrot 10 x 500 | 🟢 **0.298** | 🔴 0.364 | 🟢 **0.294** | 0.331 | 0.325 |
| NBody 10 x 250000 | 0.1 | 0.109 | 🟢 **0.0598** | 0.146 | 🔴 0.41 |
| Permute 10 x 1000 | 0.179 | 0.24 | 🟢 **0.142** | 0.251 | 🔴 0.326 |
| Queens 10 x 1000 | 0.0988 | 0.266 | 🟢 **0.0837** | 0.152 | 🔴 0.303 |
| Sieve 10 x 3000 | 0.294 | 🔴 0.359 | 🟢 **0.269** | 0.298 | 0.298 |
| Storage 10 x 1000 | 🟢 **0.249** | 0.694 | 🔴 2.87 | 0.588 | 0.525 |
| Towers 10 x 600 | 0.268 | 🔴 0.401 | 🟢 **0.0951** | 0.172 | 0.388 |

### compiled: peak memory, MB

<!-- chart: public-awfy-compiled-memory unit=" MB" title="Are We Fast Yet, compiled: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-20, load 13-28, best of 5, measured under load" -->
![Are We Fast Yet, compiled: peak memory, MB](../../charts/public-awfy-compiled-memory.svg)

| | Fledge release | Fledge fast | C++ | Java | C# |
|---|---:|---:|---:|---:|---:|
| DeltaBlue 10 x 12000 | 🔴 258 | 🔴 258 | 🟢 **22.1** | 158 | 66.9 |
| Richards 10 x 100 | 🔴 2.18e+03 | 🔴 2.18e+03 | 🟢 **1.7** | 47.7 | 39.2 |
| Json 10 x 100 | 🔴 428 | 🔴 428 | 🟢 **4.1** | 205 | 48.1 |
| CD 10 x 250 | 1.88e+03 | 🔴 1.98e+03 | 🟢 **7.5** | 185 | 45.5 |
| Havlak 10 x 1500 | 🔴 2.85e+03 | 🔴 2.9e+03 | 🟢 **29.9** | 554 | 68.2 |
| Bounce 10 x 1500 | 🟢 **1.2** | 🟢 **1.2** | 1.3 | 🔴 66.8 | 44 |
| List 10 x 1500 | 🟢 **1.2** | 🟢 **1.2** | 1.4 | 🔴 47.2 | 43.8 |
| Mandelbrot 10 x 500 | 🟢 **1.2** | 🟢 **1.2** | 1.3 | 🔴 39.8 | 35.8 |
| NBody 10 x 250000 | 🟢 **1.2** | 🟢 **1.2** | 1.3 | 🔴 41.5 | 35.9 |
| Permute 10 x 1000 | 1.7 | 1.7 | 🟢 **1.4** | 🔴 40.9 | 37 |
| Queens 10 x 1000 | 14.2 | 14.2 | 🟢 **1.4** | 🔴 54.7 | 44.9 |
| Sieve 10 x 3000 | 1.5 | 1.6 | 🟢 **1.3** | 🔴 88.5 | 44.7 |
| Storage 10 x 1000 | 🟢 **1.7** | 🟢 **1.7** | 7.6 | 🔴 261 | 44.8 |
| Towers 10 x 600 | 🔴 754 | 🔴 754 | 🟢 **1.5** | 42.6 | 38.5 |

### interpreters: run time, seconds

**The Ruby column is not right, its times are too slow.** It was measured on 18 December 2026 with an x86-64 Ruby 3.4.2, which this Mac translates with Rosetta; all other languages ran as ARM64 programs. It will be measured again before 1.0.

<!-- chart: public-awfy-interp-time unit=" s" title="Are We Fast Yet, interpreters: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 13-20, best of 5, measured under load" -->
![Are We Fast Yet, interpreters: run time, seconds](../../charts/public-awfy-interp-time.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| DeltaBlue 1 x 12000 | 0.675 | 🟢 **0.0352** | 0.109 | 0.0589 | 🔴 0.742 | 0.222 | 0.413 | 0.409 | 0.205 |
| Richards 1 x 100 | 3.68 | 0.162 | 0.148 | 🟢 **0.0931** | 🔴 5.26 | 0.198 | 1.24 | 2.72 | 0.523 |
| Json 1 x 100 | 0.409 | 0.0669 | 0.0978 | 🟢 **0.05** | 🔴 1.1 | 0.33 | 0.755 | 0.632 | 0.106 |
| CD 1 x 250 | 1.7 | 0.0972 | 0.13 | 🟢 **0.0831** | 🔴 2.72 | 0.581 | 1.14 | 1.46 | 0.379 |
| Havlak 1 x 1500 | 1.99 | 0.131 | 0.156 | 🟢 **0.122** | 🔴 4.42 | 0.568 | 1.62 | 3.06 | 1.28 |
| Bounce 1 x 1500 | 0.264 | 🟢 **0.0364** | 0.0775 | 0.0425 | 🔴 1.85 | 0.0689 | 0.33 | 0.697 | 0.0974 |
| List 1 x 1500 | 🔴 1.93 | 0.0917 | 0.0954 | 🟢 **0.0482** | 1.48 | 0.239 | 0.289 | 0.65 | 0.0835 |
| Mandelbrot 1 x 500 | 0.136 | 0.0436 | 0.0886 | 0.048 | 🔴 0.957 | 0.0913 | 0.832 | 0.316 | 🟢 **0.038** |
| NBody 1 x 250000 | 0.137 | 🟢 **0.019** | 0.0718 | 0.0377 | 🔴 1.54 | 0.104 | 0.821 | 0.604 | 0.0277 |
| Permute 1 x 1000 | 0.33 | 0.0312 | 0.0951 | 0.0543 | 🔴 2.7 | 0.176 | 0.528 | 0.782 | 🟢 **0.0273** |
| Queens 1 x 1000 | 0.227 | 🟢 **0.0342** | 0.0875 | 0.0415 | 🔴 1.15 | 0.109 | 0.362 | 0.512 | 0.0411 |
| Sieve 1 x 3000 | 0.221 | 🟢 **0.0431** | 0.114 | 0.0732 | 🔴 1.93 | 0.104 | 0.896 | 0.667 | 0.0525 |
| Storage 1 x 1000 | 0.392 | 0.185 | 0.111 | 🟢 **0.0796** | 🔴 1.92 | 0.298 | 1.08 | 1.54 | 0.429 |
| Towers 1 x 600 | 0.419 | 0.0476 | 0.0892 | 🟢 **0.042** | 🔴 1.84 | 0.163 | 0.421 | 0.687 | 🟢 **0.0428** |

### interpreters: peak memory, MB

**The Ruby column is not right, its times are too slow.** It was measured on 18 December 2026 with an x86-64 Ruby 3.4.2, which this Mac translates with Rosetta; all other languages ran as ARM64 programs. It will be measured again before 1.0.

<!-- chart: public-awfy-interp-memory unit=" MB" title="Are We Fast Yet, interpreters: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18, load 13-20, best of 5, measured under load" -->
![Are We Fast Yet, interpreters: peak memory, MB](../../charts/public-awfy-interp-memory.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| DeltaBlue 1 x 12000 | 35.3 | 39.3 | 🔴 75.8 | 69.2 | 🟢 **28.8** | 67.1 | 30.1 | 37.6 | 36 |
| Richards 1 x 100 | 🔴 224 | 🔴 229 | 39.5 | 36.8 | 9.8 | 40.7 | 20.7 | 🟢 **2.1** | 2.8 |
| Json 1 x 100 | 49.4 | 56.8 | 47.5 | 67.4 | 11.7 | 🔴 70.6 | 22.6 | 14.2 | 🟢 **6.3** |
| CD 1 x 250 | 190 | 🔴 216 | 62.6 | 57.4 | 19.2 | 78.1 | 23.8 | 17.8 | 🟢 **9.1** |
| Havlak 1 x 1500 | 🔴 305 | 🔴 303 | 91.1 | 110 | 🟢 **44.7** | 97.2 | 51.5 | 78.8 | 62.8 |
| Bounce 1 x 1500 | 5.4 | 7.1 | 39 | 🔴 40.3 | 9.8 | 38.5 | 21 | 2.4 | 🟢 **2.2** |
| List 1 x 1500 | 5.4 | 6.4 | 37.5 | 34.3 | 9 | 🔴 46.1 | 18.2 | 1.9 | 🟢 **1.8** |
| Mandelbrot 1 x 500 | 4.7 | 6.5 | 🔴 38.3 | 31.1 | 9.2 | 🔴 37.8 | 15.8 | 🟢 **1.5** | 1.8 |
| NBody 1 x 250000 | 5 | 6.7 | 39.4 | 🔴 42.6 | 9.6 | 38.7 | 17.9 | 🟢 **1.5** | 1.8 |
| Permute 1 x 1000 | 4.7 | 6.3 | 36.1 | 32.9 | 9 | 🔴 43.5 | 18.2 | 🟢 **1.9** | 🟢 **1.9** |
| Queens 1 x 1000 | 6 | 7.8 | 🔴 41.9 | 39.7 | 9 | 39 | 19.1 | 🟢 **1.9** | 🟢 **1.9** |
| Sieve 1 x 3000 | 4.9 | 6.3 | 38.3 | 46.8 | 10.4 | 40.3 | 🔴 89.1 | 5 | 🟢 **3.3** |
| Storage 1 x 1000 | 🔴 426 | 🔴 428 | 67.3 | 55.2 | 9.7 | 121 | 19.9 | 19.8 | 🟢 **4.4** |
| Towers 1 x 600 | 🔴 80.1 | 🔴 81.6 | 37.8 | 34.1 | 9.2 | 44.6 | 17.9 | 🟢 **1.9** | 2 |

### System load during the runs

| task | started | load before | load after |
|---|---|---:|---:|
| DeltaBlue compiled | 2026-12-18 18:36 | 🔴 18.9 | 🟢 **17.6** |
| DeltaBlue interp | 2026-12-18 18:36 | 🔴 18.9 | 🟢 **17.6** |
| Richards compiled | 2026-12-18 18:36 | 🟢 **17.6** | 🔴 18.7 |
| Richards interp | 2026-12-18 18:36 | 🟢 **17.6** | 🔴 18.7 |
| Json compiled | 2026-12-18 18:38 | 🔴 18.2 | 🟢 **16.8** |
| Json interp | 2026-12-18 18:38 | 🔴 18.2 | 🟢 **16.8** |
| CD compiled | 2026-12-18 18:39 | 19.3 | 19.6 |
| CD interp | 2026-12-18 18:39 | 19.3 | 19.6 |
| Havlak compiled | 2026-12-18 18:40 | 🔴 19.7 | 🟢 **17.1** |
| Havlak interp | 2026-12-18 18:40 | 🔴 19.7 | 🟢 **17.1** |
| Bounce compiled | 2026-12-18 19:13 | 12.8 | 12.8 |
| Bounce interp | 2026-12-18 19:13 | 12.8 | 12.8 |
| List compiled | 2026-12-18 19:14 | 🟢 **12.8** | 🔴 13.4 |
| List interp | 2026-12-18 19:14 | 🟢 **12.8** | 🔴 13.4 |
| Mandelbrot compiled | 2026-12-18 19:15 | 13.9 | 14.2 |
| Mandelbrot interp | 2026-12-18 19:15 | 13.9 | 14.2 |
| NBody compiled | 2026-12-18 19:15 | 14.2 | 14.1 |
| NBody interp | 2026-12-18 19:15 | 14.2 | 14.1 |
| Permute compiled | 2026-12-18 19:16 | 🔴 14.1 | 🟢 **13.4** |
| Permute interp | 2026-12-18 19:16 | 🔴 14.1 | 🟢 **13.4** |
| Queens compiled | 2026-12-18 19:16 | 🟢 **14.0** | 🔴 15.3 |
| Queens interp | 2026-12-18 19:16 | 🟢 **14.0** | 🔴 15.3 |
| Sieve compiled | 2026-12-18 19:17 | 🟢 **15.3** | 🔴 16.8 |
| Sieve interp | 2026-12-18 19:17 | 🟢 **15.3** | 🔴 16.8 |
| Storage compiled | 2026-12-20 19:59 | 27.2 | 27.6 |
| Storage interp | 2026-12-18 19:17 | 🔴 16.3 | 🟢 **15.5** |
| Towers compiled | 2026-12-18 19:19 | 14.0 | 13.9 |
| Towers interp | 2026-12-18 19:19 | 14.0 | 13.9 |

<!-- /results -->
