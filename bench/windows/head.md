# Fledge on Windows

A table of its own: another processor, system and other compiler versions, so do not compare it with the tables of the Mac.

- Intel Core i9-14900K (8 performance and 16 efficiency cores), 64 GB, Windows 11 Pro, power plan "Balanced", 1 January 2027.
  Before the start 1.4 to 2.1 of 32 logical processors were busy, after the end 1.6 to 2.2.
- Fledge 1.0, commit 9fcc9b9d, built with Rust 1.99.1 (GNU); its C goes through gcc 16.2.
- C and C++: gcc 16.2 and clang 23.1 of MinGW-w64, `-O3`; C is the faster of the two, C++ is clang. Rust 1.99.1 (GNU).
- .NET 10.0.405, OpenJDK 25.0.5, Kotlin 2.5.0, Go 1.27.5, Swift 6.4.4, Zig 0.17.1 (Zig: ReleaseSafe, Zig fast: ReleaseFast).
- Node.js 26.14, Bun 1.5, Deno 2.9.10, PHP 8.6.1, Python 3.15.2, PyPy 8.0.1, Ruby 4.0.10 (built without YJIT for Windows), Lua 5.5.1, LuaJIT 2.1.

🟢 is the best value of a row and 🔴 the worst; lower is better. Every difference counts: there are no ties. Differences of a few
percent can also come from the measurement. Equal rounded values are both marked. Times are of the whole process, so the
start of .NET and the JVM counts. Without Metal, Objective-C and assembly, which do not run here.

fib measures the optimiser more than the calls: Fledge puts small recursive functions into themselves a few times, and then gcc
computes equal calls only once (bench/README.md). So nearly only the start of the program is left of its time.

Measured with `python bench/run.py 5 --min --no-ties --with-runtime` and `python bench/run.py 5 --scripting --no-ties`.
The other groups are measured with bench/threads, bench/jobs, bench/points, bench/ecs, bench/interfaces, bench/f32, bench/generics and
bench/public/plb2, and with bench/public/awfy and kostya, bench/parallel, bench/modules and bench/flagship, in the same run, one after
the other. The outputs are in raw/, and `python bench/windows/tables.py` makes this page.

**Two of the largest losses, brainfuck and `Stack[T]`, have a known cause.** Fledge builds with gcc on Windows, and MinGW's gcc reaches thread-local variables through a
slow function (`__emutls_get_address`). In a trial with commit 59161f1c the same generated C built with clang took 3.0 s instead of 27 s in kostya's
brainfuck, 0.27 s instead of 1.41 s in `Stack[T]` and 0.113 s instead of 0.183 s in words. The tables show Fledge as it is.

**Very large programs have two faults on Windows.** `fledge build --release` fails for 100 000 lines in 256 files (os error 206: the command line of
the link step is too long), so bench/scale has no release times here. `fledge run` of 1 000 000 lines stopped in 22 of 40 runs in the JIT. 400 000 lines and
fewer never did. Numbers and causes are in raw/extra/scale.txt. The other outputs in raw/extra are of bench/parallel/channel_latency.py, bench/intern,
bench/runtime and of the JIT without index proofs and without index checks.

Against the run of commit efa24f3b two days earlier the median of Fledge did not change. Slower by 10 % or more: wcount with 8 threads (1.86 before, 2.39 now),
logscope with all threads in the JIT (2.1, 2.43), hist (0.114, 0.127) and pipe with 1 thread (0.971, 1.07). Faster: logscope with all threads in
the release build (1.76, 1.47), dispatch (0.088, 0.075), wcount and pipe with 32 threads in the fast build, random shuffle and the build of minidb after a change.
These were measured once and not repeated with the two builds by turns; such programs differed as much between earlier runs of this PC.

Not measured: C++ and Kotlin in bench/parallel, Java and Kotlin in json and the larger program logscope, Python in audio, image and window, C in regex:
their libraries are not installed. The modules crypto, http, jobs, llm, mail, postgres, process, sqlite, websocket and zip, and clbg and hanabi.
