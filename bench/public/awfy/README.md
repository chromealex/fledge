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

Not measured yet.

<!-- /results -->
