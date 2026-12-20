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
- Towers passes the optional disk link from pop to push. The same link moves between piles.
  Each move still detaches the disk, checks its size, links it to the new pile and increments the count.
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

The December 20 rerun of Json, DeltaBlue, CD and Havlak uses native Ruby 4.0 with YJIT.
Ruby 4 defines a built-in Set. For Havlak, the Ruby process loads [som_set.rb](som_set.rb) before
the harness so the suite can define its own Set with Vector storage. The measured command includes
this setup and the original result checks.

## Results

The 20 December runs of [Towers](towers-20dec.jsonl) and [List](list-20dec.jsonl) include each
individual sample. The VM runs two-variant match statements directly in bytecode from `8a835b3d`.
The compiler used for these two runs was built at `2845b4ea`.

<!-- results -->

**Measured under load** (other jobs ran on the machine; load average in the last table): to be re-measured on an idle machine. Earlier runs on December 18 may be off by 50 to 120 ms. See [the clock of macOS](../../README.md#the-clock-of-macos).

### compiled: run time, seconds

<!-- chart: public-awfy-compiled-time unit=" s" title="Are We Fast Yet, compiled: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-20, load 8-21, best of 3–5, measured under load" -->
![Are We Fast Yet, compiled: run time, seconds](../../charts/public-awfy-compiled-time.svg)

| | Fledge release | Fledge fast | C++ | Java | C# |
|---|---:|---:|---:|---:|---:|
| DeltaBlue 10 x 12000 | 🟢 **0.119** | 0.178 | 0.164 | 0.224 | 🔴 0.384 |
| Richards 10 x 100 | 0.679 | 🔴 1.27 | 0.645 | 🟢 **0.562** | 0.803 |
| Json 10 x 100 | 🟢 **0.321** | 🔴 0.69 | 🟢 **0.315** | 0.555 | 0.542 |
| CD 10 x 250 | 0.488 | 🔴 0.667 | 🟢 **0.318** | 0.369 | 0.635 |
| Havlak 10 x 1500 | 🟢 **0.503** | 0.723 | 1.2 | 0.572 | 🔴 1.44 |
| Bounce 10 x 1500 | 0.1 | 🔴 0.286 | 🟢 **0.0898** | 0.128 | 0.26 |
| List 10 x 1500 | 0.304 | 🔴 0.83 | 🟢 **0.162** | 0.231 | 0.446 |
| Mandelbrot 10 x 500 | 🟢 **0.298** | 🔴 0.364 | 🟢 **0.294** | 0.331 | 0.325 |
| NBody 10 x 250000 | 0.1 | 0.109 | 🟢 **0.0598** | 0.146 | 🔴 0.41 |
| Permute 10 x 1000 | 0.179 | 0.24 | 🟢 **0.142** | 0.251 | 🔴 0.326 |
| Queens 10 x 1000 | 0.0988 | 0.266 | 🟢 **0.0837** | 0.152 | 🔴 0.303 |
| Sieve 10 x 3000 | 🟢 **0.242** | 🔴 0.368 | 0.275 | 0.308 | 0.309 |
| Storage 10 x 1000 | 🟢 **0.252** | 0.752 | 🔴 3.51 | 0.633 | 0.699 |
| Towers 10 x 600 | 0.142 | 0.312 | 🟢 **0.0949** | 0.172 | 🔴 0.392 |

### compiled: peak memory, MB

<!-- chart: public-awfy-compiled-memory unit=" MB" title="Are We Fast Yet, compiled: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-20, load 8-21, best of 3–5, measured under load" -->
![Are We Fast Yet, compiled: peak memory, MB](../../charts/public-awfy-compiled-memory.svg)

| | Fledge release | Fledge fast | C++ | Java | C# |
|---|---:|---:|---:|---:|---:|
| DeltaBlue 10 x 12000 | 46.1 | 45.6 | 🟢 **26.6** | 🔴 160 | 63.3 |
| Richards 10 x 100 | 3.5 | 3.4 | 🟢 **1.8** | 🔴 45 | 39.8 |
| Json 10 x 100 | 🟢 **1.8** | 🟢 **1.8** | 6.9 | 🔴 206 | 48.8 |
| CD 10 x 250 | 223 | 🔴 240 | 🟢 **12.8** | 186 | 46.6 |
| Havlak 10 x 1500 | 398 | 378 | 🟢 **38.1** | 🔴 553 | 68.2 |
| Bounce 10 x 1500 | 🟢 **1.2** | 🟢 **1.2** | 1.3 | 🔴 66.8 | 44 |
| List 10 x 1500 | 🟢 **1.3** | 🟢 **1.3** | 1.8 | 🔴 47 | 44 |
| Mandelbrot 10 x 500 | 🟢 **1.2** | 🟢 **1.2** | 1.3 | 🔴 39.8 | 35.8 |
| NBody 10 x 250000 | 🟢 **1.2** | 🟢 **1.2** | 1.3 | 🔴 41.5 | 35.9 |
| Permute 10 x 1000 | 1.7 | 1.7 | 🟢 **1.4** | 🔴 40.9 | 37 |
| Queens 10 x 1000 | 14.2 | 14.2 | 🟢 **1.4** | 🔴 54.7 | 44.9 |
| Sieve 10 x 3000 | 1.8 | 1.9 | 🟢 **1.2** | 🔴 105 | 44.8 |
| Storage 10 x 1000 | 🟢 **1.7** | 🟢 **1.7** | 8.1 | 🔴 249 | 46.1 |
| Towers 10 x 600 | 4 | 4 | 🟢 **1.7** | 🔴 42.9 | 38.9 |

### interpreters: run time, seconds

<!-- chart: public-awfy-interp-time unit=" s" title="Are We Fast Yet, interpreters: run time, seconds" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-20, load 8-19, best of 3–5, measured under load" -->
![Are We Fast Yet, interpreters: run time, seconds](../../charts/public-awfy-interp-time.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| DeltaBlue 1 x 12000 | 0.393 | 🟢 **0.0363** | 0.09 | 0.0681 | 🔴 0.765 | 0.191 | 0.209 | 0.431 | 0.23 |
| Richards 1 x 100 | 3.1 | 0.164 | 0.154 | 🟢 **0.117** | 🔴 5.6 | 0.199 | 0.883 | 2.82 | 0.527 |
| Json 1 x 100 | 0.401 | 0.131 | 0.0764 | 🟢 **0.0508** | 🔴 1.11 | 0.334 | 0.378 | 0.656 | 0.111 |
| CD 1 x 250 | 1.2 | 0.101 | 0.117 | 🟢 **0.088** | 🔴 2.86 | 0.588 | 0.592 | 1.52 | 0.415 |
| Havlak 1 x 1500 | 1.24 | 🟢 **0.122** | 0.152 | 0.142 | 🔴 5.06 | 0.59 | 0.924 | 3.39 | 1.51 |
| Bounce 1 x 1500 | 0.264 | 🟢 **0.0364** | 0.0775 | 0.0425 | 🔴 1.85 | 0.0689 | – | 0.697 | 0.0974 |
| List 1 x 1500 | 1.37 | 0.092 | 0.0788 | 🟢 **0.049** | 🔴 1.48 | 0.229 | 0.182 | 0.647 | 0.0828 |
| Mandelbrot 1 x 500 | 0.136 | 0.0436 | 0.0886 | 0.048 | 🔴 0.957 | 0.0913 | – | 0.316 | 🟢 **0.038** |
| NBody 1 x 250000 | 0.137 | 🟢 **0.019** | 0.0718 | 0.0377 | 🔴 1.54 | 0.104 | – | 0.604 | 0.0277 |
| Permute 1 x 1000 | 0.33 | 0.0312 | 0.0951 | 0.0543 | 🔴 2.7 | 0.176 | – | 0.782 | 🟢 **0.0273** |
| Queens 1 x 1000 | 0.227 | 🟢 **0.0342** | 0.0875 | 0.0415 | 🔴 1.15 | 0.109 | – | 0.512 | 0.0411 |
| Sieve 1 x 3000 | 0.221 | 🟢 **0.0431** | 0.114 | 0.0732 | 🔴 1.93 | 0.104 | – | 0.667 | 0.0525 |
| Storage 1 x 1000 | 0.475 | 🟢 **0.12** | 0.157 | 0.13 | 🔴 2.15 | 0.48 | 0.67 | 1.6 | 0.495 |
| Towers 1 x 600 | 0.324 | 🟢 **0.0407** | 0.076 | 0.0444 | 🔴 1.84 | 0.152 | 0.282 | 0.699 | 0.0434 |

### interpreters: peak memory, MB

<!-- chart: public-awfy-interp-memory unit=" MB" title="Are We Fast Yet, interpreters: peak memory, MB" caption="M3 Ultra, macOS 15.6, 2026-12-18 to 2026-12-20, load 8-19, best of 3–5, measured under load" -->
![Are We Fast Yet, interpreters: peak memory, MB](../../charts/public-awfy-interp-memory.svg)

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| DeltaBlue 1 x 12000 | 37.2 | 43.4 | 🔴 81.8 | 69.2 | 🟢 **28.2** | 61.9 | 🟢 **27.5** | 42.9 | 36 |
| Richards 1 x 100 | 9.8 | 14 | 🔴 45.8 | 37.1 | 9.1 | 34.6 | 17.6 | 🟢 **2.1** | 2.7 |
| Json 1 x 100 | 8.9 | 17.4 | 52.8 | 67 | 10.8 | 🔴 71.4 | 19.1 | 14.1 | 🟢 **6** |
| CD 1 x 250 | 192 | 🔴 220 | 69.7 | 57.3 | 17.8 | 77 | 20.6 | 22.2 | 🟢 **8.2** |
| Havlak 1 x 1500 | 🔴 307 | 🔴 306 | 135 | 109 | 🟢 **44.9** | 134 | 50.2 | 79.1 | 70.3 |
| Bounce 1 x 1500 | 5.4 | 7.1 | 39 | 🔴 40.3 | 9.8 | 38.5 | – | 2.4 | 🟢 **2.2** |
| List 1 x 1500 | 6.7 | 8.5 | 🔴 42.5 | 33.4 | 8.8 | 40.5 | 15.8 | 2 | 🟢 **1.8** |
| Mandelbrot 1 x 500 | 4.7 | 6.5 | 🔴 38.3 | 31.1 | 9.2 | 🔴 37.8 | – | 🟢 **1.5** | 1.8 |
| NBody 1 x 250000 | 5 | 6.7 | 39.4 | 🔴 42.6 | 9.6 | 38.7 | – | 🟢 **1.5** | 1.8 |
| Permute 1 x 1000 | 4.7 | 6.3 | 36.1 | 32.9 | 9 | 🔴 43.5 | – | 🟢 **1.9** | 🟢 **1.9** |
| Queens 1 x 1000 | 6 | 7.8 | 🔴 41.9 | 39.7 | 9 | 39 | – | 🟢 **1.9** | 🟢 **1.9** |
| Sieve 1 x 3000 | 4.9 | 6.3 | 38.3 | 🔴 46.8 | 10.4 | 40.3 | – | 5 | 🟢 **3.3** |
| Storage 1 x 1000 | 7.7 | 9.8 | 58.3 | 54.7 | 9.5 | 🔴 146 | 17.1 | 22.5 | 🟢 **4.3** |
| Towers 1 x 600 | 7 | 8.7 | 🔴 40.5 | 34.1 | 9 | 39.1 | 15.8 | 🟢 **2** | 🟢 **2** |

### System load during the runs

| task | started | load before | load after |
|---|---|---:|---:|
| DeltaBlue compiled | 2026-12-20 22:21 | 🟢 **10.1** | 🔴 12.1 |
| DeltaBlue interp | 2026-12-20 22:21 | 🟢 **10.1** | 🔴 12.1 |
| Richards compiled | 2026-12-20 21:37 | 🟢 **10.6** | 🔴 14.8 |
| Richards interp | 2026-12-20 21:37 | 🟢 **10.6** | 🔴 14.8 |
| Json compiled | 2026-12-20 22:21 | 🔴 11.2 | 🟢 **10.1** |
| Json interp | 2026-12-20 22:21 | 🔴 11.2 | 🟢 **10.1** |
| CD compiled | 2026-12-20 22:21 | 🟢 **12.1** | 🔴 15.9 |
| CD interp | 2026-12-20 22:21 | 🟢 **12.1** | 🔴 15.9 |
| Havlak compiled | 2026-12-20 22:28 | 🔴 18.8 | 🟢 **15.5** |
| Havlak interp | 2026-12-20 22:28 | 🔴 18.8 | 🟢 **15.5** |
| Bounce compiled | 2026-12-18 19:13 | 12.8 | 12.8 |
| Bounce interp | 2026-12-18 19:13 | 12.8 | 12.8 |
| List compiled | 2026-12-20 23:14 | 🔴 8.9 | 🟢 **7.7** |
| List interp | 2026-12-20 23:14 | 🔴 8.9 | 🟢 **7.7** |
| Mandelbrot compiled | 2026-12-18 19:15 | 13.9 | 14.2 |
| Mandelbrot interp | 2026-12-18 19:15 | 13.9 | 14.2 |
| NBody compiled | 2026-12-18 19:15 | 14.2 | 14.1 |
| NBody interp | 2026-12-18 19:15 | 14.2 | 14.1 |
| Permute compiled | 2026-12-18 19:16 | 🔴 14.1 | 🟢 **13.4** |
| Permute interp | 2026-12-18 19:16 | 🔴 14.1 | 🟢 **13.4** |
| Queens compiled | 2026-12-18 19:16 | 🟢 **14.0** | 🔴 15.3 |
| Queens interp | 2026-12-18 19:16 | 🟢 **14.0** | 🔴 15.3 |
| Sieve compiled | 2026-12-20 20:39 | 🔴 21.1 | 🟢 **18.9** |
| Sieve interp | 2026-12-18 19:17 | 🟢 **15.3** | 🔴 16.8 |
| Storage compiled | 2026-12-20 21:38 | 🔴 14.8 | 🟢 **13.2** |
| Storage interp | 2026-12-20 21:38 | 🔴 14.8 | 🟢 **13.2** |
| Towers compiled | 2026-12-20 23:14 | 🔴 9.4 | 🟢 **8.9** |
| Towers interp | 2026-12-20 23:14 | 🔴 9.4 | 🟢 **8.9** |

<!-- /results -->
