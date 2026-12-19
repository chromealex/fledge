# Compile time

The time from source to a finished program, for the 17 programs of the [summary charts](README.md#summary-charts): the ten
programs of [bench](README.md) and the seven [parallel](parallel/README.md) ones. `bench/compile.py` measures it, with the
commands and flags of the run time tables; the debug builds are the same without optimisation.

Three cases:

- **A new program**: the compiler has built another program before, this one never. This is what the README's chart shows.
  The folder is new, and the caches are a copy of those after the other program, so nothing of this program is in them.
- **Every cache empty**: work that a compiler does once for all programs counts too. Fledge prepares its runtime, Go and
  Zig build parts of their standard library. C, C++, Java, Kotlin and Rust keep no such cache: the two cases are the same.
- **After a change of one line**: one more line in the program, which prints; caches and outputs of the last build are there.

**Check only** looks for errors and makes no program; it starts like a new program.

The commands, without paths (`bench/compile.py` has them in full):

- Fledge: `fledge build --release`, debug `fledge build`, check `fledge check`.
- C, C++: `clang -O3`, debug `-O0`, check `-fsyntax-only`.
- Rust: `rustc -Copt-level=3 -Ccodegen-units=1` or `cargo build --release`; debug without these options; check `rustc --emit=metadata` or `cargo check`.
- Zig: `zig build-exe -O ReleaseSafe` (Zig fast: `ReleaseFast`), debug `-O Debug`, check `-fno-emit-bin`.
- Go: `go build`, debug `-gcflags='-N -l'`, check `go vet`, which looks for more than type errors.
- Swift: `swiftc -O`, debug `-Onone`, check `-typecheck`.
- C#: `dotnet publish` or `dotnet build` with `-c Release` (C# AOT: `PublishAot=true`), debug `-c Debug`, check `-p:ProduceOnlyReferenceAssembly=true`.
- Java: `javac`, check `-XDshould-stop.ifNoError=FLOW`. Kotlin: `kotlinc`, which has no check-only mode.

What a build includes:

- Fledge: checking, C code, clang and the linker, in one command. `--release --native` for the parallel programs, like C and C++.
- Rust: `rustc` for the ten programs, `cargo build` for the parallel ones, which also builds rayon and crossbeam the first time.
- Java: `javac`, and `jar` for the ten programs. Kotlin: `kotlinc`; for the ten programs it also packs its library into the jar.
- C#: `dotnet publish` for the ten programs, `dotnet build` for the parallel ones, both with the restore of packages, without
  the build server. Each parallel project holds only the one program here.
- Java and Kotlin have one kind of build, so their numbers are the same in the debug tables.
- Zig: the parallel programs are built with ReleaseFast, so they stand under "Zig fast"; the debug build is the same for both.

Downloads are not counted. Every compiler has its own cache folders for the measurement. The languages take turns, and the
output of every program is compared.

<!-- tables -->
Not measured yet.
<!-- /tables -->
