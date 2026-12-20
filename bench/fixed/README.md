# Signed Q32.32 feedback

This comparison uses the `fixed.Q32` standard type. The test in `bench/interfaces` exercises user operators
on a different format. Its scale and rounding rules differ.

Each program updates one state ten million times. The next state depends on the preceding one.
The gain, initial state and drive are signed raw values scaled by 2³². Each product uses 128 bits.
Division by 2³² rounds toward zero. The product and the sum each saturate at the signed 64-bit limits.
The drive runs through a sawtooth, `(i * 3571 & 0xffffffff) - 2³¹`. Each program prints its final state
and the XOR of all states. All timed programs use one thread.

* `damped` uses negative feedback with absolute gain just under one.
* `growing` uses positive feedback with gain just over one.
* `saturated` starts with both the gain and the state at the lower limit.

Build the compiler with `cargo build --release`. Run from the repository root with Python 3, Rust and
a C compiler with `__int128` support.

```sh
python3 bench/fixed/run.py --runs 8
python3 bench/fixed/run.py --runs 8 --previous /path/to/old/fledge
```

The optional column runs the same source through the previous compiler's `build` command.
Short checks use a Python integer reference and include Fledge's JIT and interpreter.
Every timed run must match the two integer outputs exactly. The script reverses the order each round,
discards a warm-up round and reports medians. Elapsed time includes process startup.
CPU time sums user and system time on systems with Unix resource accounting.
