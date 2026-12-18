# f32 benchmarks

nbody32 and matmul32 are bench/nbody and bench/matmul with 32-bit floats: Fledge `f32`, Rust `f32`, C and C++
`float`, Node.js and Bun with `Float32Array` and `Math.fround`, Python with `numpy.float32` (scalars for nbody,
the matrix product `a @ b` for matmul). All print the same answer; `run.py` stops if one differs. C and C++ are
built with `-O3 -ffp-contract=off`, as Fledge builds its C, so no `a * b + c` becomes one fused operation.
Lua, PHP and Ruby have no 32-bit float, so the interpreters table has no column for them. The size (steps, n) is
an argument, so no compiler can fold it; that is why `Fledge fast` matmul32 is slower than bench/matmul, whose n
is a constant (the same program in f64 with n as an argument takes as long).

```
python3 bench/f32/run.py [--runs 5] [--base OLD_FLEDGE --base-tree OLD_CHECKOUT]
```

Apple M3 Ultra, macOS 15.6, 2026-12-18, load about 23 (other agents), after all merges; median of 5 runs (run.py has no --min). rustc 1.99.1,
Apple clang 17.0.0, Node.js 22.23, Bun 1.4.5, Python 3.10 with numpy 2.2.6.

🟢 best in row, 🔴 worst in row; values within 3% (or within run-to-run noise) of each other count as a tie.

### Compiled

<!-- chart: f32-compiled unit=" s" title="f32: run time, compiled" caption="arm64 Darwin, 2026-12-18, load ~23, median of 5" -->
![f32: run time, compiled](../charts/f32-compiled.svg)

| | Fledge release | Fledge fast | Rust | C | C++ |
|---|---:|---:|---:|---:|---:|
| nbody32(5000000) | 🟢 **0.124** | 🔴 0.201 | 0.131 | 0.128 | 🟢 **0.127** |
| matmul32(800) | 🟢 **0.0426** | 🔴 0.605 | 🟢 **0.0425** | 🟢 **0.0418** | 🟢 **0.0419** |

### Interpreters

<!-- chart: f32-interp unit=" s" title="f32: run time, interpreters" caption="arm64 Darwin, 2026-12-18, load ~23, median of 5" -->
![f32: run time, interpreters](../charts/f32-interp.svg)

| | Fledge interp | Fledge JIT | Python (numpy) | Node.js | Bun |
|---|---:|---:|---:|---:|---:|
| nbody32(100000) | 0.137 | 🟢 **0.01** | 🔴 1.36 | 0.0726 | 0.0179 |
| matmul32(200) | 🔴 0.14 | 🟢 **0.0154** | 0.0567 | 0.0695 | 0.0194 |

### f64 before and after f32

bench/ programs in f64, built by the compiler before this change (f6bd297, sources with `float`) and after it.
The differences are within the noise of a loaded machine.

<!-- chart: f32-f64-check unit=" s" title="f64 programs before and after f32" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18" -->
![f64 programs before and after f32](../charts/f32-f64-check.svg)

| | release before | release after | fast before | fast after |
|---|---:|---:|---:|---:|
| fib | 🟢 **0.43** | 🟢 **0.437** | 🔴 1.05 | 🔴 1.03 |
| sieve | 🟢 **0.182** | 🟢 **0.183** | 🔴 0.211 | 🔴 0.213 |
| matmul | 0.098 | 🟢 **0.082** | 🔴 0.313 | 🔴 0.321 |
| nbody | 🟢 **0.133** | 🟢 **0.13** | 🔴 0.233 | 0.218 |
| collatz | 🟢 **0.694** | 🟢 **0.698** | 🔴 0.938 | 🔴 0.929 |
| sort | 🟢 **0.067** | 🟢 **0.0682** | 🔴 0.0946 | 🔴 0.093 |

