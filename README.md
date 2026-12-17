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
- **Two backends.** Cranelift for instant runs and tests, C through clang or gcc for optimised builds.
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
| fib(42) | 1.07 | 1.80 | 0.95 | 0.82 | 0.91 | 1.54 |
| sieve, 50M | 0.31 | 0.37 | 0.33 | 0.30 | 0.32 | 0.32 |
| matrix multiply, 800x800 | 0.19 | 0.75 | 0.19 | 0.19 | 0.18 | 0.18 |
| n-body, 5M steps | 0.30 | 0.54 | 0.24 | 0.33 | 0.32 | 0.28 |
| collatz, 5M | 0.95 | 2.50 | 1.01 | 0.97 | 0.96 | 0.95 |

Build time in milliseconds for a generated program of 2,000 functions (32,003 lines of Fledge):

| | Fledge | Rust | C | C++ |
|---|---:|---:|---:|---:|
| check only | 46 | 881 | 152 | 381 |
| debug build | 416 | 1780 | 520 | 830 |
| optimised build | 2940 | 3180 | 2350 | 2650 |

The assembly is straightforward hand-written baseline x86-64, not the fastest possible.
Five small programs do not describe a language; treat these numbers as a first look.

## Status

Version 0.1, experimental. Memory is never freed before exit and programs are single files. Programs can read arguments, standard input and files, and write files.
