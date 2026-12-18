# kostya/benchmarks

[kostya/benchmarks](https://github.com/kostya/benchmarks): programs "as the average developer would write them".
Taken here: brainfuck (a tree-walking interpreter of Brainfuck, running the suite's `bench.b` and `mandel.b`) and
primes (sieve of Atkin to 5,000,000, a trie of the primes' digits, the primes starting with 32338). Its matmul is
covered by plb2; base64 and json measure libraries, which bench/modules already compares (encoding, json).

## Source

- https://github.com/kostya/benchmarks, commit `83852b246c4f6342ba676d3f2eabc21c3089ef18` (2026-11-26), cloned to
  `upstream/` (not in git). The programs used are copied unchanged to `programs/`, with the suite's notify helpers
  (`common/libnotify`, `common/rust`, `common/go`): each program tells a listener on localhost:9001 when it starts and
  stops; with nobody listening, as here, that is one failed connect.
- Licence: MIT, Copyright (c) 2014 Konstantin Makarchev (`LICENSE` here).

## Columns and builds

The suite's `common/commands.mk`: C `clang -O3 -march=native -flto -std=c23` (here `-mcpu=native`, `-std=c2x`; the
x86-only `-Wa,-mbranches-within-32B-boundaries` dropped), C++ the same with `-std=c++23 -stdlib=libc++`, Rust `cargo
build --release` with `-C target-cpu=native`, Go `go build`, Java `javac`/`java` (OpenJDK 27), C# `dotnet build -c
Release` (.NET 10; the suite asks for .NET 11), Swift `swiftc -parse-as-library -O`. Interpreters: Node.js, Bun,
Python 3 (`bf3.py`), PyPy, PHP with the tracing JIT, Ruby with YJIT. Not used: the suite's Lua versions (they load the
notify library as a C module built for Lua 5.5 headers that Homebrew's Lua lacks), Kotlin, Zig, Crystal, D, Nim and
the other languages not installed here. primes has no C, C# or Swift version in the suite.

Fledge: `fdg/bf.fdg` and `fdg/primes.fdg`, the same steps as `bf.c` and `primes.cpp`/`primes.py`: an enum of ops with
nested loops for Brainfuck, a growing tape; for primes a `[bool]` sieve, a trie of structs with `{int: Node}`
children and a queue as an array with a read index. bf prints line by line (the C version prints byte by byte,
unbuffered). Outputs are compared before timing; primes is compared without commas (Go prints `[a b c]`).

## Results

Everything at the suite's sizes; runs over 30 s are measured once.

<!-- results -->

Not measured yet.

<!-- /results -->
