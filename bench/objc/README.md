# Calls of Objective-C methods: Fledge against Objective-C

What one message costs when Fledge calls a method of an Objective-C class, against the same call in Objective-C
compiled by clang with the flags of `fledge build --release`. Both programs (`calls.fdg`, `calls.m`) call the
methods of one class (`target.c`) in a loop and print the same answer. Median of 5 runs, Apple M3, macOS, arm64,
2026-12-22; other programs used the CPU meanwhile. Run with `../job --bench python3 bench/objc/run.py --runs 5`.

What it shows. A message without a struct or object result costs the same as in Objective-C: `extern fn` calls
`objc_msgSend` directly. A struct result costs a little more in a release build (the trampoline of std/objc.c
writes its registers to a buffer of the thread, and the binding reads them: 2.2 against 1.7 ns) and nearly three
times as much in a fast build, which calls the readers. An object that the method returns autoreleased is taken
over as ARC does (`fdg_objc_msg_claim`), so it never goes to the pool; what is left, about 16 ns, is the record
of the region that releases it and the pool of each loop round (spec/modules/objc.md).

<!-- chart: objc_calls unit=" ns" title="Calls of Objective-C methods" caption="arm64 Darwin, 2026-12-22, median of at least 5 runs" -->
![Calls of Objective-C methods](../charts/objc_calls.svg)

| | Fledge release | Fledge fast | Objective-C |
|---|---:|---:|---:|
| no arguments | 1.67 | 1.66 | 1.65 |
| an object | 1.66 | 1.66 | 1.67 |
| two integers, two doubles | 1.67 | 1.66 | 1.66 |
| struct result | 2.23 | 🔴 4.72 | 🟢 **1.68** |
| autoreleased result | 23.6 | 🔴 28.1 | 🟢 **7.49** |

Before these changes (main of 2026-12-22 morning): struct result 3.39 / 9.66 ns, autoreleased result 26.8 / 30.5 ns.
