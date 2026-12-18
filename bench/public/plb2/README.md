# plb2

[Programming Language Benchmark v2](https://github.com/attractivechaos/plb2) by Attractive Chaos: four CPU-bound
tasks where every language implements the same algorithm, single-threaded, without library help: nqueen (15 queens,
bit masks), matmul (two 1500 x 1500 matrices), sudoku (4000 hard puzzles, the kudoku algorithm) and bedcov (overlaps
of two sets of 1,000,000 intervals with an implicit interval tree).

## Source

- https://github.com/attractivechaos/plb2, commit `1181b3b83fea52ee85a66548845f8bf92e33fb67` (2025-01-30), cloned
  to `upstream/` (not in git). The programs of the suite are copied unchanged to `programs/`.
- Licence: CC0 1.0 for the repository (`LICENSE` here); the C and some other files also carry an MIT header by
  Attractive Chaos, kept as they are.

## Columns and builds

Compiled: Fledge release (`fledge build --release --native`), Fledge fast (`fledge build`), and the suite's C, Rust,
Go, Java, C# and Swift programs, built as the suite's Makefiles say: `clang -O3 -fwrapv -flto`, `rustc -C opt-level=3`,
`go build` (Go 1.27), `javac` + `java` (OpenJDK 27), `swiftc -Ounchecked` (Swift 6.2). C#: the suite's .csproj asks for
.NET 8 with native AOT; here .NET 10 with the JIT (`dotnet build -c Release`), to avoid downloading the AOT toolchain.
Zig is used when a `zig` compiler is installed (nqueen and matmul only). The suite has no C++.

Interpreters: Fledge interp (`fledge run --interpret`), Fledge run (the JIT, as a reference), Node.js 22 and Bun (the
same JavaScript file), Python 3.10 and PyPy 3 (the same Python file), PHP 8.6 with the tracing JIT (nqueen and matmul
only), Ruby 3.4 with YJIT (x86-64, under Rosetta 2), Lua 5.5 and LuaJIT (bedcov needs LuaJIT's `bit` library).

Every program runs with no arguments, at the suite's sizes, because not all of them read a size from the command line.
Runs over 30 s are measured once. Outputs are compared before timing (`bench.py verify`); the matmul result is compared
to 6 decimals, as the programs print different digits. Left out: the suite's Rust bedcov, which prints 8195479573
where C and all others print 8195494005.

## The Fledge ports

`fdg/*.fdg`, the same steps as the suite's C programs:

- nqueen: arrays for the masks, `<<`, `>>`, `&`, `|` on int.
- matmul: rows as `[f64]` arrays, i-k-j loop order, `a[i][k]` and the rows lifted out of the inner loop (as the
  suite's README recommends for languages that do not do it themselves); `%f` written by a small function.
- sudoku: the sparse matrix as `[u16]` arrays, the state as `[int]` arrays, one `print` per solution.
- bedcov: intervals as structs in an array, sorted with the built-in stable `sort_by` (the Rust, Go, Java and others
  use their library sort too; the C program has its own radix sort), the explicit stack of the tree walk as an array
  of small structs.

`tests/public.sh` runs the ports at small sizes in all four Fledge modes against the C programs' output
(`expected/`).

## Results

<!-- results -->

Not measured yet.

<!-- /results -->
