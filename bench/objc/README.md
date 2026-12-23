# Calls of Objective-C methods: Fledge against Objective-C

What one message costs when Fledge calls a method of an Objective-C class, against the same call in Objective-C
compiled by clang with the flags of `fledge build --release`. Both programs (`calls.fdg`, `calls.m`) call the
methods of one class (`target.c`) in a loop and print the same answer. Median of at least 5 runs, Apple M3, macOS,
arm64, 2026-12-23; runs spread by under 3%. Run with `../job --bench python3 bench/objc/run.py --runs 5`.

What it shows. A message without a struct or object result costs the same as in Objective-C: `extern fn` calls
`objc_msgSend` directly. So does a struct result in a release build: `extern fn` returns the struct as C does
(spec/modules/c.md), in registers or memory of the platform, and the binding builds its value from that; a fast
build copies the registers once more (2.3 against 1.7 ns). An object that the method returns autoreleased is
taken over as ARC does (`fdg_objc_msg_claim`), so it never goes to the pool; what is left, about twice the cost
of Objective-C, is the record of the region that releases it and the pool of the loop, drained every 64 rounds
(spec/memory.md).

<!-- chart: objc_calls unit=" ns" title="Calls of Objective-C methods" caption="arm64 Darwin, 2026-12-23, median of at least 5 runs" -->
![Calls of Objective-C methods](../charts/objc_calls.svg)

| | Fledge release | Fledge fast | Objective-C |
|---|---:|---:|---:|
| no arguments | 1.73 | 1.73 | 1.72 |
| an object | 1.74 | 1.75 | 1.75 |
| two integers, two doubles | 1.74 | 1.74 | 1.73 |
| struct result | 🟢 **1.73** | 🔴 2.31 | 🟢 **1.72** |
| autoreleased result | 15.6 | 🔴 18.8 | 🟢 **7.8** |

Before these changes (main of 2026-12-22 morning, Objective-C at 1.70 and 7.65 ns): struct result 3.39 / 9.66 ns, autoreleased result 26.8 / 30.5 ns.
