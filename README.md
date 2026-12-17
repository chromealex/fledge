# Fledge

A small compiled language designed for AI coding agents: quick to check, quick to build, easy to repair.

```
struct Item {
    name: str
    price: float
}

fn total(items: [Item]) -> float {
    var sum = 0.0
    for i in 0..len(items) {
        sum += items[i].price
    }
    return sum
}

test "total adds prices" {
    assert total([Item { name: "tea", price: 1.5 }]) == 1.5
}
```

- **The whole language fits in one prompt.** `fledge spec` prints [SPEC.md](SPEC.md).
- **Errors are JSON with ready fixes.** `fledge fix` applies them, including habits from other languages such as `let mut`, `;`, `i32` or a missing `return`.
- **Sized numbers.** `int` has 32 bits and stops on overflow instead of giving a wrong result; `long`, `u64`, `i128` and `u128` are there for more, and arrays and structs can store `u8` to `f32`.
- **Two backends.** Cranelift for instant runs and tests, C through clang or gcc for optimised builds.
- **Programs of several files.** `fledge outline` prints the headers of a file, so an agent can use it without reading all of it.
- **Tests are part of the language.** A failed `assert` reports both values.

## Use

Needs Rust and a C compiler. Tested on Linux x86-64 only.

```
cargo build --release
target/release/fledge test tests/ok/language.fledge
target/release/fledge build --release bench/nbody/nbody.fledge -o nbody
```

## Benchmarks

Median of 7 runs on a 2-core Intel Xeon at 2.1 GHz; rustc 1.97 (LLVM 22), clang 18 with -O3, NASM 2.16.
Every version prints the same answer. Reproduce with `python3 bench/run.py`.

Run time in seconds:

| | Fledge release | Fledge fast | Rust | C | C++ | Assembly |
|---|---:|---:|---:|---:|---:|---:|
| fib(42) | 1.64 | 1.77 | 1.12 | 1.02 | 1.11 | 1.54 |
| sieve, 50M | 0.29 | 0.32 | 0.36 | 0.31 | 0.30 | 0.34 |
| matrix multiply, 800x800 | 0.19 | 0.49 | 0.18 | 0.19 | 0.17 | 0.20 |
| n-body, 5M steps | 0.40 | 0.33 | 0.27 | 0.35 | 0.35 | 0.30 |
| collatz, 5M | 1.01 | 1.40 | 1.06 | 0.99 | 1.02 | 1.01 |

Only Fledge checks for overflow here, which costs up to 1.8 times the run time in fib and little in the others.

Build time in milliseconds for a generated program of 2,000 functions (32,003 lines of Fledge):

| | Fledge | Rust | C | C++ |
|---|---:|---:|---:|---:|
| check only | 67 | 948 | 132 | 436 |
| debug build | 385 | 2240 | 586 | 912 |
| optimised build | 6080 | 3480 | 2540 | 2840 |

The assembly is straightforward hand-written baseline x86-64, not the fastest possible.
Five small programs do not describe a language; treat these numbers as a first look.

## Status

Version 0.5, experimental. Memory is never freed before exit.
