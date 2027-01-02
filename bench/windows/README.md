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

## Run time, seconds

Best of 5.

| | Fledge release | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | C# | C# AOT | Java | Kotlin | Go | Swift | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 🟢 **0.00792** | 0.00807 | 🔴 1.03 | 0.509 | 0.209 | 0.488 | 0.7 | 0.75 | 0.704 | 0.712 | 0.798 | 0.702 | 0.832 | 0.503 |
| sieve | 0.18 | 0.185 | 0.2 | 0.195 | 🟢 **0.177** | 0.194 | 0.223 | 0.181 | 🔴 0.232 | 0.231 | 0.194 | 0.209 | 0.196 | 0.189 |
| matmul | 0.0768 | 0.0772 | 0.24 | 0.0783 | 0.0737 | 🟢 **0.0709** | 🔴 0.32 | 0.23 | 0.175 | 0.179 | 0.124 | 0.0793 | 0.104 | 0.103 |
| nbody | 0.152 | 0.154 | 0.163 | 🟢 **0.112** | 0.116 | 0.117 | 🔴 0.351 | 0.178 | 0.206 | 0.217 | 0.242 | 0.156 | 0.116 | 0.115 |
| collatz | 0.677 | 0.671 | 🟢 **0.479** | 0.551 | 0.549 | 0.55 | 0.767 | 🔴 0.85 | 0.74 | 0.745 | 0.705 | 0.806 | 0.701 | 0.544 |
| words | 0.171 | 0.171 | 0.236 | 0.204 | 🟢 **0.0691** | 0.157 | 🔴 0.679 | 0.609 | 0.391 | 0.39 | 0.228 | 0.578 | 0.217 | 0.157 |
| trees | 0.0408 | 🟢 **0.0406** | 0.197 | 0.117 | 0.198 | 0.216 | 0.144 | 0.0877 | 0.0879 | 0.0925 | 0.0901 | 🔴 0.292 | 0.0858 | 0.0644 |
| sort | 🟢 **0.0666** | 0.108 | 0.106 | 0.311 | 0.396 | 0.334 | 0.841 | 0.82 | 0.992 | 🔴 1.03 | 0.798 | 0.2 | 0.409 | 0.401 |
| text | 0.0791 | 0.079 | 0.207 | 0.155 | 0.113 | 0.145 | 0.362 | 0.309 | 0.301 | 0.274 | 0.201 | 🔴 0.846 | 0.106 | 🟢 **0.0763** |
| pipeline | 🟢 **0.0167** | 0.0598 | 0.106 | 0.0612 | 0.0553 | 0.0623 | 0.145 | 🔴 0.64 | 0.119 | 0.366 | 0.0656 | 0.0775 | 0.0673 | 0.0575 |

## Peak memory, MB

Fledge release with one thread, as the others.

| | Fledge release, 1 thread | Fledge fast | Rust | C | C++ | C# | C# AOT | Java | Kotlin | Go | Swift | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 6.54 | 6.57 | 4.85 | 4.18 | 4.73 | 24.2 | 9.58 | 43.2 | 🔴 44.7 | 6.09 | 8.86 | 🟢 **3.34** | 3.6 |
| sieve | 54.3 | 54.3 | 52 | 51.9 | 51.9 | 70.8 | 56.1 | 91.3 | 🔴 92.6 | 55 | 55.5 | 🟢 **50.9** | 51.2 |
| matmul | 21.4 | 21.5 | 19 | 18.8 | 18.9 | 38.7 | 23.3 | 59.6 | 🔴 62.9 | 22.3 | 22.2 | 🟢 **17.9** | 18.1 |
| nbody | 6.6 | 6.64 | 4.85 | 4.18 | 4.73 | 24.6 | 9.59 | 43.8 | 🔴 45.4 | 6.09 | 8.86 | 🟢 **3.35** | 3.6 |
| collatz | 6.54 | 6.58 | 4.85 | 4.18 | 4.73 | 23.2 | 8.43 | 43.3 | 🔴 44.8 | 6.08 | 8.86 | 🟢 **3.35** | 3.6 |
| words | 21 | 21.2 | 134 | 🟢 **20.6** | 133 | 242 | 224 | 🔴 567 | 566 | 177 | 196 | 111 | 93.6 |
| trees | 14.6 | 14.7 | 8.39 | 11.9 | 12.4 | 63.3 | 42.5 | 197 | 🔴 199 | 17.3 | 19.9 | 🟢 **5.37** | 5.55 |
| sort | 83.3 | 98.8 | 80.8 | 🟢 **26.6** | 62.4 | 🔴 161 | 144 | 149 | 152 | 79.6 | 43.4 | 54.3 | 46.3 |
| text | 🟢 **37.4** | 92.7 | 82.4 | 38.4 | 71 | 313 | 297 | 548 | 🔴 612 | 128 | 74.2 | 62.9 | 60.8 |
| pipeline | 25.7 | 62.4 | 23.4 | 22.8 | 23.3 | 42.8 | 46.9 | 64.8 | 🔴 669 | 26.5 | 26.7 | 🟢 **22.3** | 22.5 |

## Size of the program, KB

C#, Java and Kotlin with their runtime. Swift is left out: its programs need runtime DLLs beside them, which were not counted.

| | Fledge release | Fledge fast | Rust | C | C++ | C# | C# AOT | Java | Kotlin | Go | Zig | Zig fast |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 198 | 675 | 4980 | 61 | 🟢 **59.5** | 12600 | 1080 | 32400 | 🔴 38100 | 2440 | 965 | 852 |
| sieve | 201 | 675 | 4980 | 🟢 **58.8** | 61.2 | 12600 | 1080 | 32400 | 🔴 38100 | 2430 | 966 | 854 |
| matmul | 203 | 675 | 4980 | 🟢 **59.3** | 61.5 | 12600 | 1100 | 32400 | 🔴 38100 | 2430 | 966 | 854 |
| nbody | 204 | 677 | 4980 | 🟢 **62.3** | 63 | 12600 | 1100 | 32400 | 🔴 38100 | 2430 | 968 | 856 |
| collatz | 197 | 675 | 4980 | 🟢 **58.8** | 59.5 | 12600 | 1080 | 32400 | 🔴 38100 | 2430 | 966 | 852 |
| words | 236 | 677 | 5010 | 🟢 **62.3** | 75.4 | 12700 | 1520 | 32400 | 🔴 38100 | 2480 | 995 | 896 |
| trees | 218 | 676 | 4980 | 65.5 | 🟢 **61.8** | 12600 | 1090 | 32400 | 🔴 38100 | 2450 | 969 | 854 |
| sort | 242 | 676 | 5000 | 🟢 **60.7** | 90.7 | 12600 | 1230 | 32400 | 🔴 38100 | 2460 | 1010 | 928 |
| text | 222 | 677 | 4990 | 🟢 **62.1** | 69.6 | 12600 | 1120 | 32400 | 🔴 38100 | 2500 | 974 | 862 |
| pipeline | 214 | 675 | 4980 | 🟢 **59.3** | 61.2 | 12700 | 1120 | 32400 | 🔴 38100 | 2430 | 966 | 854 |

## Larger program (minidb): build time and run time, milliseconds

Median of 5.

| | Fledge | Rust | C | C++ | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| check only | 🟢 **13.9** | 155 | 102 | 499 | 578 | – | 477 | – | 140 | 🔴 1130 | 228 |
| debug build | 🟢 **117** | 413 | 180 | 760 | 633 | – | 631 | 🔴 4360 | 444 | 1890 | 1890 |
| optimised build | 1790 | 885 | 🟢 **303** | 1370 | 613 | 2850 | 735 | 4410 | 383 | 5480 | 🔴 8130 |
| run time of the optimised program | 593 | 702 | 451 | 481 | 964 | 708 | 1110 | 🔴 1190 | 591 | 1150 | 🟢 **413** |
| optimised build again, nothing changed | 132 | 364 | – | – | 425 | 🔴 1660 | – | – | 82.7 | – | 🟢 **70.4** |
| optimised build after a change in one file | 179 | 379 | 🟢 **171** | 799 | 525 | 2710 | 475 | 2610 | 361 | 5380 | 🔴 8150 |

## Run from source, seconds

Median of 5, with the time to compile.

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby | Lua 5.5 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 1.03 | 🔴 26.6 | 1.37 | 0.973 | 1.31 | 16.5 | 4.42 | 12.9 | 4.36 | 10.3 | 9.46 | 🟢 **0.873** |
| sieve | 🟢 **0.204** | 0.654 | 0.266 | 0.243 | 0.269 | 2.03 | 1.1 | 🔴 5.59 | 0.313 | 4.48 | 1.37 | 0.718 |
| matmul | 🟢 **0.234** | 2.95 | 0.442 | 0.307 | 0.368 | 11.8 | 6.65 | 🔴 43.6 | 0.545 | 24.7 | 8.56 | 0.386 |
| nbody | 🟢 **0.168** | 1.34 | 0.243 | 0.32 | 0.246 | 7.43 | 2.63 | 11 | 0.68 | 🔴 17.1 | 6.15 | 0.398 |
| collatz | 🟢 **0.511** | 4.64 | 5.05 | 1.7 | 4.82 | 10.4 | 2.05 | 🔴 46.5 | 1.29 | 15.4 | 11.7 | 1.85 |
| words | 🟢 **0.253** | 0.394 | 0.628 | 0.545 | 0.684 | 0.824 | 0.6 | 1.56 | 0.583 | 🔴 4.22 | 1.08 | 0.561 |
| trees | 0.202 | 0.784 | 🟢 **0.181** | 0.191 | 0.182 | 0.958 | 0.737 | 1.66 | 0.497 | 0.953 | 🔴 1.86 | 0.843 |
| sort | 🟢 **0.11** | 0.199 | 1.14 | 1.35 | 1.13 | 4.01 | 3.56 | 1.7 | 2.11 | 🔴 8.08 | 5.78 | 3.41 |
| text | 🟢 **0.223** | 0.293 | 0.527 | 0.445 | 0.606 | 0.452 | 0.435 | 0.639 | 0.293 | 1.07 | 🔴 2 | 1.56 |
| pipeline | 🟢 **0.109** | 0.689 | 2.02 | 0.695 | 1.95 | 🔴 5.1 | 4.77 | 2.05 | 0.358 | 3.82 | 1.42 | 0.227 |

## Start-up: hello world, milliseconds

Median of 20.

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby | Lua 5.5 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hello world | 8.7 | 7.76 | 27.1 | 11 | 29.6 | 31.4 | 33.6 | 16.7 | 21.2 | 🔴 82 | 🟢 **4.87** | 5.57 |

## Peak memory when run from source, MB

Fledge may use several threads here (sort, pipeline).

| | Fledge run | Fledge interp | Node.js | Bun | Deno | PHP | PHP JIT | Python | PyPy | Ruby | Lua 5.5 | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib | 11.2 | 9.34 | 44.7 | 14.6 | 35.8 | 25.2 | 27.2 | 11.2 | 🔴 57.2 | 17 | 🟢 **4.53** | 5.33 |
| sieve | 59.7 | 🟢 **57.3** | 92.7 | 64.1 | 84.8 | 72.9 | 74.8 | 58.9 | 73.3 | 399 | 🔴 581 | 517 |
| matmul | 27 | 24.3 | 61.6 | 42.8 | 54.2 | 57.5 | 59.5 | 🔴 84.9 | 40.6 | 31.7 | 🟢 **23.7** | 29.7 |
| nbody | 12.4 | 9.8 | 🔴 47 | 18.1 | 39.8 | 25.5 | 27.7 | 11.5 | 27.7 | 17.4 | 🟢 **4.55** | 5.36 |
| collatz | 11.7 | 9.4 | 🔴 44.9 | 15.8 | 36.6 | 25.3 | 27.2 | 11.2 | 25.1 | 17.3 | 🟢 **4.52** | 5.26 |
| words | 🟢 **27.5** | 185 | 370 | 🔴 605 | 334 | 359 | 340 | 349 | 316 | 393 | 55.6 | 72.1 |
| trees | 20.3 | 🟢 **18** | 🔴 281 | 121 | 134 | 71 | 73 | 41.4 | 95.6 | 50.7 | 130 | 183 |
| sort | 105 | 🟢 **102** | 231 | 206 | 234 | 242 | 245 | 248 | 🔴 278 | 231 | 235 | 217 |
| text | 🟢 **99.1** | 254 | 🔴 412 | 384 | 389 | 177 | 173 | 232 | 261 | 243 | 245 | 271 |
| pipeline | 68 | 65.6 | 670 | 523 | 🔴 688 | 525 | 527 | 237 | 🟢 **64.2** | 127 | 77.2 | 69.4 |
| hello world | 10.6 | 9.08 | 🔴 44.3 | 10.1 | 31.6 | 25.1 | 26.7 | 11.1 | 20.5 | 17 | 🟢 **4.5** | 5.13 |

## Threads: run time, seconds

Median of 5, on all 32 logical processors where no thread count is given.

| | Fledge release | Fledge release, 1 thread | Fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 0.138 | 🔴 2.5 | 0.185 | 0.105 | 2.41 | 🟢 **0.101** | – | – |
| pmap | 0.0382 | 0.169 | 0.04 | 0.0432 | 🔴 0.17 | 🟢 **0.0343** | – | – |
| pipe | 🟢 **0.271** | 🔴 0.665 | 0.285 | – | – | – | 0.639 | 0.299 |
| ptree | 🟢 **0.0933** | 0.991 | 0.126 | 🔴 1.2 | 0.852 | 0.231 | – | – |

## Threads: peak memory, MB

The columns with 1 thread are to be compared with each other, the rest with each other.

| | Fledge release | Fledge release, 1 thread | Fledge | rust rayon | rust rayon, 1 thread | rust std::thread | rust std mpsc | rust crossbeam |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 7.3 | 6.6 | 🔴 7.4 | 5.9 | 🟢 **4.4** | 🟢 **4.4** | – | – |
| pmap | 🔴 388.9 | 388.1 | 🔴 388.9 | 387.1 | 🟢 **385.4** | 385.9 | – | – |
| pipe | 🔴 6.9 | 🔴 6.9 | 🔴 6.9 | – | – | – | 🟢 **4.4** | 🟢 **4.4** |
| ptree | 🔴 98.3 | 78.7 | 97.3 | 39.1 | 🟢 **36.4** | 37.5 | – | – |

## Shared memory and job graphs: run time, seconds

Best of 5.

| | Fledge release | Fledge release, 1 thread | Fledge | rust rayon | rust rayon, systems in turn | rust crossbeam | c++ threads |
|---|---:|---:|---:|---:|---:|---:|---:|
| ecs | 🟢 **0.427** | 0.478 | 0.508 | 2.23 | 🔴 3.02 | – | 0.771 |
| move | 0.0113 | 0.0114 | 🔴 0.0115 | – | – | 🟢 **0.00911** | – |
| hist | 0.127 | 🔴 0.246 | 🟢 **0.0989** | 0.104 | – | – | – |
| ring | 🟢 **0.0768** | – | 0.0815 | – | – | 🔴 0.463 | – |

## Shared memory and job graphs: peak memory, MB

| | Fledge release | Fledge release, 1 thread | Fledge | rust rayon | rust rayon, systems in turn | rust crossbeam | c++ threads |
|---|---:|---:|---:|---:|---:|---:|---:|
| ecs | 🔴 19.8 | 18.9 | 🔴 19.8 | 17.3 | 🟢 **17.2** | – | 18.1 |
| move | 6.7 | 6.7 | 🔴 6.8 | – | – | 🟢 **4.3** | – |
| hist | 7.3 | 6.6 | 🔴 7.4 | 🟢 **5.8** | – | – | – |
| ring | 6.7 | – | 🔴 6.8 | – | – | 🟢 **4.3** | – |

## Points as columns: run time, seconds

Best of 5.

| | Fledge release | Fledge | C | C++ | Rust |
|---|---:|---:|---:|---:|---:|
| 1000k points x 50 | 0.107 | 🔴 0.287 | 🟢 **0.0872** | 0.0881 | 0.0953 |

## Points as columns: peak memory, MB

| | Fledge release | Fledge | C | C++ | Rust |
|---|---:|---:|---:|---:|---:|
| points | 🔴 37.4 | 🔴 37.4 | 🟢 **34.2** | 34.8 | 34.9 |

## Points run from source, seconds

Best of 5.

| | fledge interp | fledge run | python | node | bun | lua | luajit |
|---|---:|---:|---:|---:|---:|---:|---:|
| 100k points x 10 | 🔴 0.273 | 0.0315 | 0.203 | 0.0422 | 0.0295 | 0.0762 | 🟢 **0.0153** |

## Value structs (ECS): run time, seconds

Best of 5.

| | Fledge release | Fledge | fledge --release, struct | C | c, no fma | Rust |
|---|---:|---:|---:|---:|---:|---:|
| 100k entities x 1000 frames | 0.127 | 🔴 0.187 | 0.177 | 🟢 **0.123** | 🟢 **0.123** | 🟢 **0.123** |

## Value structs (ECS): peak memory, MB

| | Fledge release | Fledge | fledge --release, struct | C | c, no fma | Rust |
|---|---:|---:|---:|---:|---:|---:|
| ecs | 13.2 | 13.2 | 🔴 16.3 | 🟢 **9.8** | 🟢 **9.8** | 10.4 |

## Interfaces and operators: run time, seconds

Median of 5.

| | Fledge release | Fledge | c++ virtual | rust dyn | rust enum | C++ | Rust |
|---|---:|---:|---:|---:|---:|---:|---:|
| dispatch | 🟢 **0.075** | 🔴 0.365 | 0.125 | 0.109 | 0.083 | – | – |
| fixed | 0.147 | 🔴 0.268 | – | – | – | 🟢 **0.145** | 🟢 **0.145** |

## f32: run time, seconds

Median of 5.

| | Fledge release | Fledge fast | Rust | C | C++ |
|---|---:|---:|---:|---:|---:|
| nbody32(5000000) | 🔴 0.169 | 0.151 | 🟢 **0.118** | 0.12 | 0.12 |
| matmul32(800) | 0.0418 | 🔴 0.233 | 0.0388 | 🟢 **0.0372** | 0.0392 |

## f32 run from source, seconds

Median of 5.

| | Fledge interp | Fledge JIT | Node.js | Bun |
|---|---:|---:|---:|---:|
| nbody32(100000) | 🔴 0.142 | 🟢 **0.0122** | 0.0494 | 0.0191 |
| matmul32(200) | 🔴 0.139 | 🟢 **0.0127** | 0.0399 | 0.0202 |

## Generic code: run time, seconds

Median of 5.

| | Fledge release | Fledge release, hand-written | Fledge fast | Fledge fast, hand-written | Rust | C | C++ |
|---|---:|---:|---:|---:|---:|---:|---:|
| binary search, `T: ord`, 2M calls on [long] and [f64] | 0.225 | 🔴 0.226 | 0.184 | 🟢 **0.181** | 0.201 | 0.193 | 0.196 |
| dot product, `T: num`, 800 calls on 1M items | 0.262 | 0.262 | 0.284 | 🔴 0.299 | 0.243 | 🟢 **0.237** | 0.241 |
| `Stack[T]` with `T?`, 53M push and pop | 1.31 | 1.32 | 🔴 2.88 | 🔴 2.88 | 0.191 | 🟢 **0.177** | 0.185 |

## Generic code: build time, milliseconds

Median of 5, for Fledge without its cache.

| | Fledge | Fledge, hand-written | Rust | C | C++ |
|---|---:|---:|---:|---:|---:|
| check only | 7.11 | 🟢 **6.88** | 52 | 45.8 | 🔴 162 |
| fast build | 90.9 | 🟢 **90.4** | 172 | 118 | 🔴 265 |
| optimised build | 🔴 1000 | 🔴 1000 | 224 | 🟢 **144** | 309 |

## plb2: run time, seconds

Public suite plb2. Best of 5; slow programs ran 3 times, the slowest once. Rust: no bedcov, as its program prints another answer. Zig: its programs do not compile with Zig 0.17.

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nqueen | 🟢 **1.35** | 🔴 2.44 | 2.05 | 2.09 | 2.34 | 2.18 | 2.15 | 2.35 |
| matmul | 🟢 **0.377** | 0.841 | 0.543 | 0.568 | 0.896 | 1.46 | 🔴 1.72 | 0.556 |
| sudoku | 🟢 **0.855** | 1.26 | 1.13 | 1.8 | 1.67 | 1.79 | 🔴 2.3 | 1.29 |
| bedcov | 🟢 **0.478** | 0.53 | 0.618 | – | 0.781 | 🔴 1.56 | 1.07 | 0.808 |

## plb2: peak memory, MB

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nqueen | 6.6 | 6.64 | 🟢 **4.17** | 4.87 | 6.11 | 🔴 43.3 | 23.2 | 8.89 |
| matmul | 60.5 | 60.5 | 🟢 **55.2** | 57.9 | 59.3 | 🔴 139 | 76.4 | 60.4 |
| sudoku | 6.73 | 6.75 | 🟢 **4.15** | 4.86 | 6.77 | 🔴 69.8 | 43.6 | 9.27 |
| bedcov | 40.6 | 🟢 **40.2** | 64.7 | – | 68.8 | 🔴 565 | 107 | 83.8 |

## plb2 run from source: run time, seconds

Public suite plb2. Best of 5; slow programs ran 3 times, the slowest once. Rust: no bedcov, as its program prints another answer. Zig: its programs do not compile with Zig 0.17.

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | PHP | Ruby | LuaJIT | Lua |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nqueen | 24 | 🟢 **2.36** | 3.33 | 2.87 | 🔴 60.8 | 4.7 | 4.46 | 54.7 | 5.28 | – |
| matmul | 9.16 | 🟢 **0.965** | 1.97 | 2.89 | 64.3 | 2.38 | 15 | 🔴 97.8 | 1.69 | 29.1 |
| sudoku | 15.9 | 🟢 **1.29** | 3.24 | 2.97 | 30.4 | 5.21 | – | 🔴 47.3 | 5.02 | 20.7 |
| bedcov | 1.86 | 🟢 **0.54** | 1.95 | 1.77 | 🔴 36.7 | 4.27 | – | 14.7 | 8.08 | – |

## plb2 run from source: peak memory, MB

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | PHP | Ruby | LuaJIT | Lua |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nqueen | 9.74 | 12.4 | 🔴 44.8 | 17.3 | 11.3 | 25.7 | 23.3 | 16.9 | 🟢 **5.29** | – |
| matmul | 🟢 **64** | 67.1 | 102 | 71.4 | 🔴 274 | 80.3 | 129 | 70.1 | 75.8 | 82.9 |
| sudoku | 10.6 | 13.5 | 49.1 | 27 | 12.3 | 🔴 59.3 | – | 17.4 | 6.05 | 🟢 **4.82** |
| bedcov | 🟢 **44.7** | 47.9 | 354 | 456 | 434 | 388 | – | 318 | 🔴 581 | – |

## awfy: run time, seconds

Public suite Are We Fast Yet, 10 iterations compiled and 1 from source. Best of 5; slow programs ran 3 times, the slowest once.

| | Fledge release | Fledge fast | C++ | Java | C# |
|---|---:|---:|---:|---:|---:|
| DeltaBlue | 0.303 | 0.389 | 🟢 **0.138** | 0.206 | 🔴 0.428 |
| Richards | 0.431 | 🔴 0.688 | 🟢 **0.398** | 0.429 | 0.609 |
| Json | 1.83 | 🔴 2.95 | 🟢 **0.284** | 0.54 | 0.485 |
| CD | 0.851 | 🔴 1.11 | 🟢 **0.302** | 0.316 | 0.58 |
| Havlak | 2.52 | 🔴 3.41 | 0.868 | 🟢 **0.464** | 1.06 |
| Bounce | 🟢 **0.068** | 0.162 | 0.0764 | 0.13 | 🔴 0.222 |
| List | 0.219 | 0.295 | 🟢 **0.124** | 0.173 | 🔴 0.417 |
| Mandelbrot | 🟢 **0.23** | 🔴 0.321 | 0.238 | 0.281 | 0.265 |
| NBody | 0.0746 | 0.0845 | 🟢 **0.059** | 0.131 | 🔴 0.292 |
| Permute | 0.148 | 0.248 | 🟢 **0.119** | 0.21 | 🔴 0.292 |
| Queens | 0.0955 | 0.16 | 🟢 **0.0683** | 0.152 | 🔴 0.273 |
| Sieve | 0.143 | 🟢 **0.137** | 🔴 0.234 | 0.233 | 0.224 |
| Storage | 🟢 **0.219** | 1.87 | 🔴 2.2 | 0.394 | 0.403 |
| Towers | 0.104 | 0.255 | 🟢 **0.0785** | 0.171 | 🔴 0.351 |

## awfy: peak memory, MB

| | Fledge release | Fledge fast | C++ | Java | C# |
|---|---:|---:|---:|---:|---:|
| DeltaBlue | 29.8 | 29.8 | 🟢 **11.1** | 🔴 131 | 68.4 |
| Richards | 6.64 | 6.68 | 🟢 **4.88** | 🔴 52.1 | 27.6 |
| Json | 7.13 | 7.17 | 🟢 **4.92** | 🔴 667 | 46.7 |
| CD | 153 | 166 | 🟢 **5.79** | 🔴 543 | 44.6 |
| Havlak | 290 | 295 | 🟢 **10.8** | 🔴 674 | 64.4 |
| Bounce | 6.61 | 6.67 | 🟢 **4.88** | 🔴 96.2 | 42.7 |
| List | 6.6 | 6.66 | 🟢 **4.88** | 🔴 57.6 | 39.2 |
| Mandelbrot | 6.61 | 6.66 | 🟢 **4.87** | 🔴 46.6 | 24.5 |
| NBody | 6.62 | 6.67 | 🟢 **4.88** | 🔴 47.1 | 24.7 |
| Permute | 6.72 | 6.78 | 🟢 **4.88** | 🔴 47.5 | 25.7 |
| Queens | 6.64 | 6.71 | 🟢 **4.88** | 🔴 60.3 | 41.6 |
| Sieve | 6.65 | 6.73 | 🟢 **4.87** | 🔴 147 | 42.9 |
| Storage | 7.04 | 7.09 | 🟢 **4.93** | 🔴 656 | 45.3 |
| Towers | 9.42 | 9.48 | 🟢 **4.88** | 🔴 49.2 | 27.5 |

## awfy run from source: run time, seconds

Public suite Are We Fast Yet, 10 iterations compiled and 1 from source. Best of 5; slow programs ran 3 times, the slowest once.

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| DeltaBlue | 0.255 | 0.0774 | 0.0696 | 🟢 **0.0617** | 0.257 | 0.184 | 0.325 | 🔴 0.326 | 0.146 |
| Richards | 1.55 | 🟢 **0.0825** | 0.0887 | 0.0859 | 1.64 | 0.151 | 🔴 1.74 | 🔴 1.74 | 0.463 |
| Json | 0.348 | 0.341 | 0.0619 | 🟢 **0.0538** | 0.358 | 0.303 | 🔴 0.542 | 0.451 | 0.0896 |
| CD | 0.939 | 0.169 | 0.0899 | 🟢 **0.08** | 1 | 0.551 | 🔴 1.13 | 0.913 | 0.304 |
| Havlak | 1.09 | 0.408 | 🟢 **0.124** | 0.133 | 1.58 | 0.495 | 1.42 | 🔴 2.21 | 1.08 |
| Bounce | 0.175 | 🟢 **0.0287** | 0.0515 | 0.0455 | 0.557 | 0.0553 | 🔴 0.608 | 0.438 | 0.049 |
| List | 0.244 | 🟢 **0.0402** | 0.0546 | 0.0479 | 0.493 | 0.167 | 🔴 0.634 | 0.365 | 0.0858 |
| Mandelbrot | 0.0813 | 0.0399 | 0.056 | 0.0449 | 0.417 | 0.0579 | 🔴 0.634 | 0.174 | 🟢 **0.0296** |
| NBody | 0.0898 | 🟢 **0.0195** | 0.0449 | 0.0425 | 0.607 | 0.0617 | 🔴 1.02 | 0.328 | 0.0274 |
| Permute | 0.236 | 0.0339 | 0.0561 | 0.0521 | 0.824 | 0.139 | 🔴 0.833 | 0.536 | 🟢 **0.0297** |
| Queens | 0.0782 | 🟢 **0.0266** | 0.0498 | 0.0407 | 0.429 | 0.0757 | 🔴 0.616 | 0.337 | 0.0458 |
| Sieve | 0.088 | 🟢 **0.0285** | 0.0675 | 0.0631 | 0.736 | 0.0701 | 🔴 0.928 | 0.39 | 0.0552 |
| Storage | 0.355 | 0.204 | 🟢 **0.0784** | 0.0954 | 0.832 | 0.292 | 0.811 | 🔴 1.14 | 0.356 |
| Towers | 0.198 | 🟢 **0.0358** | 0.0561 | 0.0421 | 0.497 | 0.131 | 🔴 0.662 | 0.49 | 0.0435 |

## awfy run from source: peak memory, MB

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | Ruby | Lua | LuaJIT |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| DeltaBlue | 39.1 | 42 | 🔴 75.8 | 57.4 | 28.2 | 54.2 | 🟢 **27.1** | 37.2 | 40 |
| Richards | 11 | 14.7 | 🔴 47.7 | 28.1 | 11.6 | 28.3 | 17 | 🟢 **4.65** | 6.2 |
| Json | 12.3 | 16.5 | 54.4 | 57.2 | 12 | 🔴 60.7 | 19 | 🟢 **6.67** | 9.7 |
| CD | 156 | 🔴 179 | 65.5 | 47.1 | 17.9 | 62.6 | 20 | 🟢 **7.09** | 11.8 |
| Havlak | 284 | 🔴 307 | 123 | 102 | 🟢 **32.6** | 63.6 | 36.5 | 52.9 | 67.8 |
| Bounce | 10.6 | 13.3 | 🔴 48.4 | 31 | 11.2 | 27.1 | 18.6 | 🟢 **4.62** | 5.42 |
| List | 10 | 12.6 | 🔴 47.8 | 23.7 | 11.2 | 34.6 | 17.3 | 🟢 **4.61** | 5.36 |
| Mandelbrot | 9.85 | 12.6 | 🔴 47.7 | 21.2 | 11.2 | 25.6 | 17.4 | 🟢 **4.65** | 5.36 |
| NBody | 10.1 | 12.9 | 🔴 48.4 | 32.5 | 11.3 | 26.4 | 17.3 | 🟢 **4.66** | 5.36 |
| Permute | 9.92 | 12.8 | 🔴 46.2 | 22.6 | 11.2 | 32.1 | 17.1 | 🟢 **4.64** | 5.37 |
| Queens | 9.94 | 12.9 | 🔴 48.3 | 28.8 | 11.2 | 27.5 | 17.5 | 🟢 **4.64** | 5.37 |
| Sieve | 9.93 | 12.3 | 48.9 | 30.3 | 11.2 | 28 | 🔴 71.9 | 🟢 **4.85** | 6.62 |
| Storage | 10.9 | 13.7 | 🔴 62.1 | 44.9 | 11.8 | 59.2 | 18.7 | 🟢 **6.23** | 7.79 |
| Towers | 10.5 | 13.6 | 🔴 46.7 | 24.3 | 11.2 | 33 | 17.3 | 🟢 **4.63** | 5.5 |

## kostya: run time, seconds

Public suite kostya/benchmarks. Best of 5; slow programs ran 3 times, the slowest once. The brainfuck program mandel.b is left out: in a trial Fledge did not end within 100 seconds, C took 10.7.

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| bf-bench | 25.9 | 🔴 40 | 1.02 | 0.868 | 0.987 | 0.951 | 🟢 **0.849** | 1.05 | 3.63 |
| primes | 0.0721 | 🔴 0.138 | – | 🟢 **0.0429** | 0.116 | 0.0662 | 0.134 | – | – |

## kostya: peak memory, MB

| | Fledge release | Fledge fast | C | C++ | Rust | Go | Java | C# | Swift |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| bf-bench | 6.94 | 7.93 | 4.92 | 5.51 | 🟢 **4.91** | 7.2 | 🔴 48.4 | 28.4 | 15.1 |
| primes | 112 | 112 | – | 91.9 | 🟢 **81.1** | 85.5 | 🔴 155 | – | – |

## kostya run from source: run time, seconds

Public suite kostya/benchmarks. Best of 5; slow programs ran 3 times, the slowest once. The brainfuck program mandel.b is left out: in a trial Fledge did not end within 100 seconds, C took 10.7.

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | PHP | Ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| bf-bench | 15.7 | 40.1 | 🟢 **1.9** | 2.32 | 31 | 6.18 | 43.3 | 🔴 45.2 |
| primes | 0.229 | 🟢 **0.146** | 0.155 | 0.173 | 1.22 | 0.529 | – | 🔴 1.34 |

## kostya run from source: peak memory, MB

| | Fledge interp | Fledge run | Node.js | Bun | Python | PyPy | PHP | Ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| bf-bench | 🟢 **10.7** | 13.7 | 48.5 | 27.1 | 16.4 | 🔴 61.6 | 24.6 | 17.9 |
| primes | 121 | 🟢 **119** | 232 | 128 | 201 | 🔴 282 | – | 219 |

## Parallel programs, 32 threads: run time, seconds

Best of 3. Without C++, Kotlin and PHP: they need oneTBB, kotlinx.coroutines and fork. Swift has no value where its number of threads cannot be set.

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 0.137 | 0.184 | 0.119 | 0.106 | 0.186 | 🔴 0.303 | 0.219 | 0.221 | 🟢 **0.102** |
| pmap | 🟢 **0.0298** | 0.0302 | 0.0373 | 0.0433 | 0.0376 | 🔴 0.301 | 0.0879 | 0.0447 | 0.0334 |
| pipe | 0.434 | 0.476 | 🔴 9.12 | 0.443 | 🟢 **0.393** | 1.16 | 2.64 | 2.13 | 1.75 |
| ptree | 🟢 **0.0842** | 0.122 | 0.411 | 🔴 1.16 | 0.0851 | 0.118 | 0.885 | 0.765 | 0.884 |
| psort | 🟢 **0.11** | 0.116 | 🔴 0.688 | 🟢 **0.11** | 0.305 | 0.612 | 0.317 | 0.316 | 0.233 |
| wcount | 1.72 | 2.02 | 1.59 | 2.78 | 🔴 3.21 | 3 | 2.01 | 1.66 | 🟢 **1.5** |
| utree | 0.12 | 0.157 | 0.147 | 🟢 **0.107** | 0.115 | 0.203 | 🔴 0.309 | 0.152 | 0.244 |

## Parallel programs, 32 threads: peak memory, MB

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 7.3 | 7.4 | 5.3 | 6.5 | 7.9 | 🔴 46.6 | 25.9 | 14 | 🟢 **4** |
| pmap | 389 | 389 | 387 | 387 | 391 | 🔴 431 | 408 | 394 | 🟢 **385** |
| pipe | 7.6 | 7.7 | 4.8 | 5.2 | 7.6 | 🔴 180 | 47 | 17.6 | 🟢 **4.1** |
| ptree | 96.1 | 97.3 | 71.6 | 🟢 **39.5** | 99.8 | 439 | 🔴 462 | 122 | 43.1 |
| psort | 198 | 199 | 387 | 🟢 **197** | 392 | 🔴 446 | 422 | 400 | 386 |
| wcount | 1800 | 1800 | 1930 | 1230 | 1870 | 🔴 3380 | 2330 | 1420 | 🟢 **1210** |
| utree | 9.2 | 9.3 | 5.6 | 6.2 | 43.5 | 🔴 571 | 43.9 | 88.7 | 🟢 **4.2** |

## Parallel programs, 8 threads: run time, seconds

Best of 3. Without C++, Kotlin and PHP: they need oneTBB, kotlinx.coroutines and fork. Swift has no value where its number of threads cannot be set.

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 0.329 | 0.452 | 0.317 | 0.311 | 0.472 | 🔴 0.544 | 0.52 | 0.523 | 🟢 **0.309** |
| pmap | 0.0355 | 🟢 **0.0347** | 0.0396 | 0.0406 | 0.0455 | 🔴 0.179 | 0.1 | 0.0515 | 0.0384 |
| pipe | 0.301 | 0.311 | 0.871 | 0.32 | 0.28 | 0.666 | 🔴 1.03 | 0.591 | 🟢 **0.264** |
| ptree | 0.152 | 0.236 | 0.415 | 🔴 1.15 | 🟢 **0.11** | 0.111 | 0.986 | – | 0.765 |
| psort | 🟢 **0.147** | 0.158 | 🔴 0.876 | 0.152 | 0.544 | 0.744 | 0.699 | – | 0.395 |
| wcount | 2.39 | 🔴 3.64 | 🟢 **1.25** | 1.78 | 1.93 | 2.37 | 1.71 | 1.64 | 1.28 |
| utree | 0.34 | 0.41 | 0.373 | 🟢 **0.306** | 🟢 **0.306** | 0.43 | 0.408 | – | 🔴 0.666 |

## Parallel programs, 8 threads: peak memory, MB

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 6.8 | 6.9 | 4.8 | 5.4 | 6 | 🔴 43.6 | 25.2 | 13.4 | 🟢 **3.6** |
| pmap | 388 | 388 | 386 | 386 | 389 | 🔴 427 | 407 | 394 | 🟢 **385** |
| pipe | 7 | 7 | 4.4 | 5.1 | 6.1 | 🔴 104 | 45.7 | 15.9 | 🟢 **3.8** |
| ptree | 90.6 | 90.2 | 69.8 | 🟢 **37.6** | 88.1 | 🔴 447 | 292 | – | 37.7 |
| psort | 198 | 198 | 386 | 🟢 **196** | 389 | 243 | 🔴 421 | – | 385 |
| wcount | 715 | 715 | 690 | 🟢 **504** | 827 | 🔴 2340 | 920 | 840 | 731 |
| utree | 7.3 | 7.4 | 4.9 | 5.3 | 57.4 | 🔴 524 | 43.2 | – | 🟢 **3.7** |

## Parallel programs, 1 thread: run time, seconds

Best of 3. Without C++, Kotlin and PHP: they need oneTBB, kotlinx.coroutines and fork. Swift has no value where its number of threads cannot be set.

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 2.5 | 3.46 | 2.44 | 2.4 | 3.62 | 3.65 | 3.74 | 🔴 3.81 | 🟢 **2.39** |
| pmap | 🟢 **0.146** | 🟢 **0.146** | 0.164 | 0.17 | 0.175 | 0.193 | 🔴 0.357 | 0.191 | 0.167 |
| pipe | 1.07 | 🔴 1.11 | 0.839 | 0.285 | 🟢 **0.174** | 0.229 | 0.687 | 0.342 | 0.25 |
| ptree | 0.846 | 🔴 1.39 | 0.746 | 0.858 | 0.526 | 🟢 **0.163** | 1.21 | – | 0.307 |
| psort | 🟢 **0.429** | 0.491 | 3.29 | 0.881 | 3.21 | 2.79 | 🔴 3.73 | – | 1.62 |
| wcount | 4.65 | 7.36 | 🟢 **3.02** | 4.5 | 4.68 | 🔴 10.2 | 6.08 | 5.41 | 3.41 |
| utree | 2.62 | 🔴 3.1 | 2.38 | 2.37 | 🟢 **2.32** | 2.35 | 2.8 | – | 2.43 |

## Parallel programs, 1 thread: peak memory, MB

| | Fledge release | Fledge fast | C | Rust | Go | Java | C# | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| psum | 6.6 | 6.7 | 4.6 | 5.1 | 5.5 | 🔴 41.4 | 24.6 | 13 | 🟢 **3.6** |
| pmap | 388 | 388 | 386 | 386 | 388 | 🔴 425 | 406 | 393 | 🟢 **385** |
| pipe | 6.8 | 6.9 | 4.4 | 5 | 5.5 | 🔴 112 | 26.7 | 13.8 | 🟢 **3.7** |
| ptree | 78.7 | 78.8 | 68.9 | 37 | 82.7 | 🔴 334 | 290 | – | 🟢 **35.5** |
| psort | 387 | 387 | 386 | 195 | 198 | 237 | 🔴 426 | – | 🟢 **194** |
| wcount | 346 | 346 | 350 | 379 | 455 | 🔴 935 | 400 | 507 | 🟢 **334** |
| utree | 6.7 | 6.8 | 4.7 | 5 | 39.1 | 🔴 324 | 41.9 | – | 🟢 **3.6** |

## Parallel programs from source, 32 threads: run time, seconds

Best of 3. Without C++, Kotlin and PHP: they need oneTBB, kotlinx.coroutines and fork. Swift has no value where its number of threads cannot be set.

| | Fledge interp | Fledge run | Node.js | Bun | Python |
|---|---:|---:|---:|---:|---:|
| psum | 0.114 | 🟢 **0.0194** | 0.127 | 0.127 | 🔴 0.501 |
| pmap | 0.0174 | 🟢 **0.0151** | 0.0823 | 0.0822 | 🔴 0.331 |
| pipe | 🟢 **0.0513** | 0.0553 | 0.936 | 1.72 | 🔴 3 |
| ptree | 🔴 0.685 | 🟢 **0.0466** | 0.0877 | 0.0959 | 0.264 |
| psort | 0.0415 | 🟢 **0.0227** | 0.146 | 0.146 | 🔴 1.13 |
| wcount | 0.79 | 🟢 **0.53** | 2.2 | 2.21 | 🔴 2.83 |
| utree | 0.0767 | 🟢 **0.015** | 0.0911 | 0.101 | 🔴 0.529 |

## Parallel programs from source, 32 threads: peak memory, MB

Python starts worker processes; only the first one is counted.

| | Fledge interp | Fledge run | Node.js | Bun | Python |
|---|---:|---:|---:|---:|---:|
| psum | 🟢 **12.9** | 13.4 | 🔴 332 | 163 | 17.6 |
| pmap | 🟢 **49.7** | 51.4 | 🔴 291 | 165 | 58.1 |
| pipe | 🟢 **11.6** | 14.1 | 🔴 345 | 165 | 16.5 |
| ptree | 44.7 | 40.3 | 🔴 382 | 196 | 🟢 **17.5** |
| psort | 🟢 **32.2** | 34 | 🔴 372 | 191 | 77 |
| wcount | 597 | 592 | 🔴 1080 | 943 | 🟢 **282** |
| utree | 🟢 **12.9** | 14.3 | 🔴 367 | 155 | 17.8 |

## Parallel programs from source, 8 threads: run time, seconds

Best of 3. Without C++, Kotlin and PHP: they need oneTBB, kotlinx.coroutines and fork. Swift has no value where its number of threads cannot be set.

| | Fledge interp | Fledge run | Node.js | Bun | Python |
|---|---:|---:|---:|---:|---:|
| psum | 0.273 | 🟢 **0.0312** | 0.16 | 0.223 | 🔴 0.627 |
| pmap | 0.0217 | 🟢 **0.0136** | 0.052 | 0.0439 | 🔴 0.251 |
| pipe | 0.0523 | 🟢 **0.0415** | 0.334 | 0.759 | 🔴 2.74 |
| ptree | 🔴 0.56 | 0.0639 | 0.0489 | 🟢 **0.0465** | 0.139 |
| psort | 0.0598 | 🟢 **0.0215** | 0.133 | 0.102 | 🔴 1.03 |
| wcount | 0.853 | 🟢 **0.598** | 2.08 | 2.02 | 🔴 2.31 |
| utree | 0.14 | 🟢 **0.0174** | 0.0592 | 0.0531 | 🔴 0.617 |

## Parallel programs from source, 8 threads: peak memory, MB

Python starts worker processes; only the first one is counted.

| | Fledge interp | Fledge run | Node.js | Bun | Python |
|---|---:|---:|---:|---:|---:|
| psum | 🟢 **10.7** | 12.9 | 🔴 118 | 54.4 | 17.6 |
| pmap | 🟢 **48.7** | 50.9 | 🔴 149 | 93.3 | 58 |
| pipe | 🟢 **10.9** | 13.5 | 🔴 144 | 58 | 16.4 |
| ptree | 29.6 | 30.9 | 🔴 134 | 109 | 🟢 **17.4** |
| psort | 🟢 **30.1** | 32.7 | 🔴 156 | 132 | 74.8 |
| wcount | 354 | 🟢 **341** | 589 | 🔴 624 | 346 |
| utree | 🟢 **11.3** | 13.6 | 🔴 123 | 60.5 | 17.7 |

## Parallel programs from source, 1 thread: run time, seconds

Best of 3. Without C++, Kotlin and PHP: they need oneTBB, kotlinx.coroutines and fork. Swift has no value where its number of threads cannot be set.

| | Fledge interp | Fledge run | Node.js | Bun | Python |
|---|---:|---:|---:|---:|---:|
| psum | 1.93 | 🟢 **0.17** | 0.894 | 1.68 | 🔴 3.75 |
| pmap | 0.0945 | 🟢 **0.0241** | 0.0612 | 0.0498 | 🔴 0.827 |
| pipe | 0.298 | 🟢 **0.113** | 0.221 | 0.229 | 🔴 5.1 |
| ptree | 🔴 0.78 | 0.299 | 0.0534 | 🟢 **0.0476** | 0.17 |
| psort | 0.334 | 🟢 **0.0587** | 0.339 | 0.0713 | 🔴 2.55 |
| wcount | 1.24 | 🟢 **0.749** | 2.67 | 🔴 2.81 | 2.25 |
| utree | 0.985 | 🟢 **0.0594** | 0.0957 | 0.0886 | 🔴 3.53 |

## Parallel programs from source, 1 thread: peak memory, MB

Python starts worker processes; only the first one is counted.

| | Fledge interp | Fledge run | Node.js | Bun | Python |
|---|---:|---:|---:|---:|---:|
| psum | 🟢 **10.4** | 12.8 | 🔴 54.4 | 26.4 | 17.6 |
| pmap | 🟢 **48.4** | 50.8 | 🔴 94.5 | 65.5 | 58 |
| pipe | 🟢 **10.7** | 13.4 | 🔴 67.4 | 34.4 | 16.5 |
| ptree | 22.9 | 25.4 | 🔴 72.8 | 45.4 | 🟢 **17.5** |
| psort | 🟢 **48.1** | 50.8 | 🔴 92.2 | 86.8 | 74.9 |
| wcount | 154 | 🟢 **121** | 286 | 🔴 455 | 298 |
| utree | 🟢 **10.6** | 13.2 | 🔴 58.4 | 30.8 | 17.7 |

## Modules: run time, seconds

Best of 5, fs and log best of 3. The C programs are built with clang. fs copy mostly measures the disk and Windows Defender.

| | Fledge release | Fledge release, no SIMD code by hand | Fledge fast | C | C++ | Rust | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| audio: tones, 1000 | 🟢 **0.0789** | – | 0.0842 | 0.156 | – | 🔴 0.157 | – | – | – | – | – | – | – |
| audio: mix, 48000 | 🟢 **0.5** | – | 0.528 | 0.529 | – | 🔴 0.534 | – | – | – | – | – | – | – |
| c: add, 300M calls | 0.113 | – | 🔴 0.218 | 🟢 **0.11** | – | 0.111 | – | – | – | – | – | – | – |
| c: text, 50M calls | 0.689 | – | 0.701 | 🟢 **0.0841** | – | 🔴 1.4 | – | – | – | – | – | – | – |
| cli: help | 🟢 **0.0331** | – | 0.0477 | – | – | 🔴 0.333 | – | – | – | – | – | – | – |
| cli: parse | 🟢 **0.0941** | – | 0.125 | – | – | 🔴 0.767 | – | – | – | – | – | – | – |
| collections: counter | 🟢 **0.0377** | – | 0.0471 | – | 0.0395 | 0.043 | 0.0784 | 0.043 | 0.127 | 🔴 0.17 | 0.061 | 0.0834 | 0.0665 |
| collections: deque | 0.31 | – | 0.631 | – | 0.0318 | 🟢 **0.028** | 0.938 | 🔴 0.993 | 0.173 | 0.187 | 0.62 | – | 0.0591 |
| collections: heap | 0.174 | – | 0.218 | – | 0.118 | 🟢 **0.0964** | 🔴 0.536 | 0.161 | 0.437 | 0.451 | 0.316 | – | 0.15 |
| collections: lru | 🟢 **0.0702** | – | 0.0977 | – | 🔴 0.23 | 0.0885 | 0.176 | 0.15 | 0.139 | 0.14 | 0.164 | 0.156 | 0.174 |
| collections: set | 🟢 **0.0592** | – | 0.0782 | – | 🔴 0.243 | 0.0689 | 0.104 | 0.0748 | 0.199 | 0.211 | 0.104 | 0.0998 | 0.078 |
| collections: sorted_map | 0.135 | – | 0.102 | – | 0.241 | 🟢 **0.1** | 🔴 0.707 | 0.508 | 0.6 | 0.538 | 0.157 | – | – |
| config: env | 🟢 **0.0583** | – | 0.0718 | – | – | 🔴 0.116 | – | – | – | – | – | – | – |
| config: toml | 0.072 | – | 🔴 0.086 | – | – | 🟢 **0.0654** | – | – | – | – | – | – | – |
| csv: parse | 0.483 | – | 🔴 0.6 | – | – | 🟢 **0.253** | – | – | – | – | – | – | – |
| csv: stream | 0.459 | – | 🔴 0.502 | – | – | 🟢 **0.141** | – | – | – | – | – | – | – |
| csv: write | 0.454 | – | 🔴 0.573 | – | – | 🟢 **0.125** | – | – | – | – | – | – | – |
| encoding: base64 | 0.0348 | 🔴 0.0451 | 🟢 **0.0344** | 0.0432 | – | 0.0435 | – | – | – | – | – | – | – |
| encoding: hex | 🟢 **0.0384** | 0.179 | 0.0392 | 0.185 | – | 🔴 0.295 | – | – | – | – | – | – | – |
| encoding: numbers | 🟢 **0.0179** | 0.018 | 🔴 0.0457 | 0.0187 | – | 0.0272 | – | – | – | – | – | – | – |
| fs: copy | 🟢 **6.1** | – | 6.13 | – | – | 🔴 6.55 | – | – | – | – | – | – | – |
| fs: walk | 🔴 0.272 | – | 0.265 | 0.109 | – | 🟢 **0.0171** | – | – | – | – | – | – | – |
| image: png-read | 🟢 **0.0702** | – | 0.0703 | 🔴 0.158 | – | 0.081 | – | – | – | – | – | – | – |
| image: jpeg-read | 🟢 **0.0482** | – | 🟢 **0.0482** | 🔴 0.064 | – | 0.0542 | – | – | – | – | – | – | – |
| image: resize | 0.084 | – | 🟢 **0.0811** | – | – | 🔴 0.16 | – | – | – | – | – | – | – |
| image: png-write | 0.201 | – | 0.203 | 🔴 1.37 | – | 🟢 **0.129** | – | – | – | – | – | – | – |
| image: jpeg-write | 🟢 **0.13** | – | 🟢 **0.13** | 0.274 | – | 🔴 0.303 | – | – | – | – | – | – | – |
| image: png-small | 🔴 1.74 | – | 🔴 1.74 | 1.19 | – | 🟢 **0.952** | – | – | – | – | – | – | – |
| json: parse | 0.062 | – | 0.141 | – | – | 0.0616 | 0.217 | 🟢 **0.031** | – | – | 0.129 | 🔴 0.219 | 0.0677 |
| json: read | 0.052 | – | 0.124 | – | – | 🟢 **0.0323** | 0.249 | 0.07 | – | – | 0.0564 | 🔴 0.427 | 0.0372 |
| json: write | 0.0589 | – | 0.136 | – | – | 🟢 **0.0384** | 0.281 | 0.0907 | – | – | 0.0793 | 🔴 0.595 | 0.0544 |
| log: jsonl | 🔴 0.616 | – | 0.615 | – | – | 🟢 **0.565** | – | – | – | – | – | – | – |
| log: text | 0.425 | – | 🟢 **0.421** | – | – | 🔴 1.96 | – | – | – | – | – | – | – |
| math: explog | 0.11 | – | 🔴 0.112 | 🟢 **0.104** | – | 0.107 | – | – | – | – | – | – | – |
| math: trig | 0.102 | – | 0.106 | 🔴 0.113 | – | 🟢 **0.101** | – | – | – | – | – | – | – |
| random: floats | 0.0429 | – | 🔴 0.0787 | 🟢 **0.0384** | – | 0.0436 | – | – | – | – | – | – | – |
| random: ints | 0.0463 | – | 🔴 0.0558 | 🟢 **0.0421** | – | 0.0484 | – | – | – | – | – | – | – |
| random: shuffle | 0.289 | – | 🟢 **0.224** | 0.243 | – | 🔴 0.344 | – | – | – | – | – | – | – |
| regex: captures | 0.0696 | 0.105 | 0.0792 | – | – | 🟢 **0.0684** | 0.351 | 0.332 | 0.202 | 0.298 | 0.153 | 🔴 6.79 | – |
| regex: ignorecase | 🟢 **0.0505** | 0.0995 | 0.052 | – | – | 0.0563 | 0.391 | 0.381 | 0.62 | 0.759 | 2.53 | 🔴 26.1 | – |
| regex: ips | 0.0978 | 0.112 | 0.0983 | – | – | 🟢 **0.0954** | 0.54 | 0.425 | 0.744 | 0.838 | 1.95 | 🔴 21.1 | – |
| regex: replace | 0.084 | 🟢 **0.0826** | 0.0866 | – | – | 0.0944 | 0.368 | 0.289 | 0.883 | 0.999 | 2.16 | 🔴 13.8 | – |
| terminal: style, 1M | 🟢 **0.095** | – | 0.177 | 0.128 | – | 🔴 1.02 | – | – | – | – | – | – | – |
| terminal: progress, 1M | 0.0574 | – | 0.0626 | 🟢 **0.0555** | – | 🔴 0.152 | – | – | – | – | – | – | – |
| time: format | 🟢 **0.074** | – | 0.0998 | 0.181 | – | 🔴 0.309 | – | – | – | – | – | – | – |
| time: now | 🟢 **0.344** | – | 0.359 | 🔴 0.438 | – | 0.399 | – | – | – | – | – | – | – |
| time: parse | 🟢 **0.101** | – | 0.129 | – | – | 🔴 0.164 | – | – | – | – | – | – | – |
| unicode: case | 🟢 **0.0897** | – | 0.0938 | – | – | 🔴 0.197 | – | – | – | – | – | – | – |
| unicode: count | 🟢 **0.108** | – | 0.134 | – | – | 🔴 0.159 | – | – | – | – | – | – | – |
| unicode: nfc | 0.0933 | – | 🟢 **0.0895** | – | – | 🔴 0.162 | – | – | – | – | – | – | – |
| vector: particles, 200k x 100 | 0.0582 | – | 0.0671 | 🟢 **0.041** | – | 🔴 0.0777 | – | – | – | – | – | – | – |
| vector: transform, 1000k x 100 | 0.26 | – | 🔴 0.282 | 0.233 | – | 🟢 **0.131** | – | – | – | – | – | – | – |
| window: shapes, 1000 frames | 0.207 | – | 🔴 0.208 | 🟢 **0.196** | – | 0.203 | – | – | – | – | – | – | – |
| window: sprites, 1000 frames | 🟢 **0.708** | – | 0.711 | 0.846 | – | 🔴 0.881 | – | – | – | – | – | – | – |

## Modules: peak memory, MB

| | Fledge release | Fledge release, no SIMD code by hand | Fledge fast | C | C++ | Rust | C# | C# AOT | Java | Kotlin | Go | Swift | Zig |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| audio: tones | 6.6 | – | 🔴 6.7 | 🟢 **4.4** | – | 4.9 | – | – | – | – | – | – | – |
| audio: mix | 28.2 | – | 🔴 28.3 | 🟢 **25.7** | – | 25.9 | – | – | – | – | – | – | – |
| c: add | 6.6 | – | 🔴 6.7 | 🟢 **4.2** | – | 4.9 | – | – | – | – | – | – | – |
| c: text | 6.6 | – | 🔴 6.7 | 🟢 **4.2** | – | 4.9 | – | – | – | – | – | – | – |
| cli: help | 🔴 6.7 | – | 🔴 6.7 | – | – | 🟢 **5.3** | – | – | – | – | – | – | – |
| cli: parse | 🔴 6.7 | – | 🔴 6.7 | – | – | 🟢 **5.4** | – | – | – | – | – | – | – |
| collections: counter | 9.8 | – | 9.9 | – | 9.6 | 6.5 | 30.9 | 13.4 | 101.3 | 🔴 174.9 | 8.9 | 11.7 | 🟢 **5.4** |
| collections: deque | 39 | – | 39.1 | – | 🟢 **30.2** | 37.2 | 360.5 | 344.9 | 334.8 | 336.4 | 🔴 475.8 | – | 57.3 |
| collections: heap | 10.9 | – | 11 | – | 🟢 **8.9** | 9.2 | 41.2 | 23.9 | 89.3 | 🔴 90.3 | 21.1 | – | 10.2 |
| collections: lru | 10.1 | – | 10.2 | – | 8 | 9.1 | 57.1 | 39.8 | 159.7 | 🔴 161.1 | 20 | 11.9 | 🟢 **6.5** |
| collections: set | 16.6 | – | 16.7 | – | 42.6 | 🟢 **12.9** | 59.3 | 41.2 | 149.5 | 🔴 150.5 | 20.6 | 21 | 18.3 |
| collections: sorted_map | 13.5 | – | 13.5 | – | 24.6 | 🟢 **11.5** | 55.1 | 35.4 | 81.9 | 🔴 83 | 14.7 | – | – |
| config: env | 🔴 35.8 | – | 🔴 35.8 | – | – | 🟢 **30.4** | – | – | – | – | – | – | – |
| config: toml | 🟢 **42.4** | – | 🟢 **42.4** | – | – | 🔴 122.7 | – | – | – | – | – | – | – |
| csv: parse | 218.5 | – | 🟢 **218.3** | – | – | 🔴 282.8 | – | – | – | – | – | – | – |
| csv: stream | 6.7 | – | 🔴 6.8 | – | – | 🟢 **5** | – | – | – | – | – | – | – |
| csv: write | 65.2 | – | 🔴 65.3 | – | – | 🟢 **37.3** | – | – | – | – | – | – | – |
| encoding: base64 | 🔴 113.5 | 🔴 113.5 | 🔴 113.5 | 🟢 **110.9** | – | 111.1 | – | – | – | – | – | – | – |
| encoding: hex | 134.8 | 134.8 | 🔴 134.9 | 🟢 **132.2** | – | 133.4 | – | – | – | – | – | – | – |
| encoding: numbers | 52.4 | 52.4 | 52.5 | 🟢 **50** | – | 🔴 69.2 | – | – | – | – | – | – | – |
| fs: copy | 🔴 6.9 | – | 🔴 6.9 | – | – | 🟢 **5.6** | – | – | – | – | – | – | – |
| fs: walk | 6.7 | – | 🔴 6.8 | 🟢 **4.3** | – | 5 | – | – | – | – | – | – | – |
| image: png-read | 🟢 **76** | – | 🟢 **76** | 84 | – | 🔴 85 | – | – | – | – | – | – | – |
| image: jpeg-read | 🟢 **53** | – | 🟢 **53** | 67 | – | 🔴 85 | – | – | – | – | – | – | – |
| image: resize | 🟢 **67** | – | 🟢 **67** | – | – | 🔴 157 | – | – | – | – | – | – | – |
| image: png-write | 🟢 **101** | – | 🟢 **101** | 🔴 148 | – | 146 | – | – | – | – | – | – | – |
| image: jpeg-write | 🟢 **64** | – | 🟢 **64** | 67 | – | 🔴 85 | – | – | – | – | – | – | – |
| image: png-small | 🟢 **99** | – | 🟢 **99** | 🔴 170 | – | 111 | – | – | – | – | – | – | – |
| json: parse | 72.4 | – | 72.4 | – | – | 72.7 | 49.4 | 🟢 **30** | – | – | 72.8 | 🔴 230.4 | 106.4 |
| json: read | 31.9 | – | 31.9 | – | – | 🟢 **31.5** | 🔴 63.8 | 46.6 | – | – | 43.2 | 62.6 | 34.7 |
| json: write | 🟢 **39.6** | – | 🟢 **39.6** | – | – | 🟢 **39.6** | 🔴 87.1 | 70.8 | – | – | 55 | 78.4 | 47.7 |
| log: jsonl | 🟢 **6.7** | – | 6.8 | – | – | 🔴 18.1 | – | – | – | – | – | – | – |
| log: text | 🟢 **6.7** | – | 6.8 | – | – | 🔴 9.8 | – | – | – | – | – | – | – |
| math: explog | 🔴 6.6 | – | 🔴 6.6 | 🟢 **4.2** | – | 4.9 | – | – | – | – | – | – | – |
| math: trig | 🔴 6.6 | – | 🔴 6.6 | 🟢 **4.2** | – | 4.9 | – | – | – | – | – | – | – |
| random: floats | 6.5 | – | 🔴 6.6 | 🟢 **4.2** | – | 4.8 | – | – | – | – | – | – | – |
| random: ints | 6.5 | – | 🔴 6.6 | 🟢 **4.2** | – | 4.8 | – | – | – | – | – | – | – |
| random: shuffle | 45.5 | – | 🔴 45.6 | 🟢 **41.8** | – | 42.5 | – | – | – | – | – | – | – |
| regex: captures | 106.2 | 106.2 | 106.3 | – | – | 🟢 **102.2** | 428.8 | 415.6 | 283.3 | 🔴 473.5 | 132.8 | 205.4 | – |
| regex: ignorecase | 104 | 103.9 | 104 | – | – | 🟢 **102.3** | 418.8 | 402.4 | 256.7 | 🔴 436.5 | 126.5 | 205.3 | – |
| regex: ips | 104 | 104 | 104.1 | – | – | 🟢 **102.6** | 417.7 | 402.3 | 351.7 | 🔴 541.2 | 214.2 | 296.3 | – |
| regex: replace | 194.9 | 194.9 | 195 | – | – | 🟢 **193.2** | 🔴 602.2 | 590.4 | 581.6 | 566.3 | 384.5 | 262.3 | – |
| terminal: style | 6.6 | – | 🔴 6.7 | 🟢 **4.2** | – | 5 | – | – | – | – | – | – | – |
| terminal: progress | 6.6 | – | 🔴 6.7 | 🟢 **4.2** | – | 5 | – | – | – | – | – | – | – |
| time: format | 6.6 | – | 🔴 6.7 | 🟢 **4.2** | – | 4.9 | – | – | – | – | – | – | – |
| time: now | 6.5 | – | 🔴 6.6 | 🟢 **4.3** | – | 4.9 | – | – | – | – | – | – | – |
| time: parse | 🟢 **6.7** | – | 🟢 **6.7** | – | – | 🔴 29.2 | – | – | – | – | – | – | – |
| unicode: case | 55 | – | 🔴 55.1 | – | – | 🟢 **52.4** | – | – | – | – | – | – | – |
| unicode: count | 22.8 | – | 🔴 22.9 | – | – | 🟢 **20.4** | – | – | – | – | – | – | – |
| unicode: nfc | 41.2 | – | 🔴 41.3 | – | – | 🟢 **39.8** | – | – | – | – | – | – | – |
| vector: particles | 10.4 | – | 🔴 12 | 🟢 **8.8** | – | 8.9 | – | – | – | – | – | – | – |
| vector: transform | 17.7 | – | 🔴 21.2 | 🟢 **15.7** | – | 15.8 | – | – | – | – | – | – | – |
| window: shapes | 10.2 | – | 🔴 10.3 | 🟢 **7.7** | – | 7.8 | – | – | – | – | – | – | – |
| window: sprites | 10.2 | – | 🔴 10.3 | 🟢 **7.7** | – | 7.9 | – | – | – | – | – | – | – |

## Modules run from source: run time, seconds

| | Fledge interp | Fledge run | Python | PHP | Node.js | Bun | Lua | LuaJIT | Ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| audio: tones, 100 | 0.0343 | 🟢 **0.0194** | – | 0.248 | 0.0587 | 0.0419 | 0.181 | 0.046 | 🔴 0.407 |
| audio: mix, 1200 | 0.0522 | 🟢 **0.0306** | – | 2.01 | 0.128 | 0.0863 | 1.16 | 0.124 | 🔴 3.57 |
| cli: help | 0.0696 | 🟢 **0.0598** | 🔴 6.49 | – | – | – | – | – | 1.42 |
| cli: parse | 🟢 **0.139** | 0.142 | 1.5 | – | 0.233 | 0.25 | – | – | 🔴 1.53 |
| collections: counter | 0.647 | 🟢 **0.0549** | 0.914 | 0.184 | 0.221 | 0.141 | 0.117 | 0.0781 | 🔴 0.973 |
| collections: deque | 0.797 | 🟢 **0.674** | 🔴 1.25 | 0.811 | – | – | – | – | 0.971 |
| collections: heap | 0.945 | 🟢 **0.238** | 🔴 1.06 | 0.484 | – | – | – | – | – |
| collections: lru | 1.38 | 🟢 **0.102** | 0.958 | 🔴 2.3 | – | – | – | – | 0.768 |
| collections: set | 0.894 | 0.0878 | 1.07 | 0.228 | 0.295 | 0.31 | 0.13 | 🟢 **0.0767** | 🔴 1.35 |
| collections: sorted_map | 🔴 0.389 | 🟢 **0.117** | – | – | – | – | – | – | – |
| config: env | 0.183 | 0.0918 | 0.123 | 0.0873 | 0.104 | 🟢 **0.0776** | 0.57 | 0.374 | 🔴 0.619 |
| config: toml | 0.162 | 0.108 | 🔴 0.383 | – | – | 🟢 **0.0628** | – | – | – |
| csv: parse | 🟢 **0.619** | 0.636 | 0.971 | 1.18 | – | – | – | – | 🔴 5.99 |
| csv: stream | 🟢 **0.501** | 0.555 | 0.519 | 1.06 | – | – | – | – | 🔴 6.05 |
| csv: write | 0.632 | 0.605 | 0.595 | 🟢 **0.317** | – | – | – | – | 🔴 1.46 |
| encoding: base64 | 🟢 **0.0355** | 0.0411 | 0.0546 | 0.0539 | 0.0527 | 0.0408 | – | – | 🔴 0.153 |
| encoding: hex | 🟢 **0.0406** | 0.046 | 0.0734 | 0.0982 | 0.0703 | 0.045 | – | – | 🔴 0.286 |
| encoding: numbers | 0.74 | 0.0616 | 🔴 1.79 | 1.06 | 0.0969 | 🟢 **0.0291** | 1.55 | – | 1.6 |
| fs: copy | 6.45 | 🟢 **6.16** | 6.98 | 🔴 11.6 | 6.75 | 7.65 | – | – | – |
| fs: walk | 0.278 | 0.272 | 0.112 | 0.638 | 0.147 | 🟢 **0.0912** | – | – | 🔴 1.77 |
| image: png-read | 🟢 **0.0724** | 0.0747 | – | 🔴 0.169 | – | – | – | – | – |
| image: jpeg-read | 🟢 **0.0506** | 0.0533 | – | 🔴 0.0859 | – | – | – | – | – |
| image: resize | 🟢 **0.084** | 0.0865 | – | 🔴 0.21 | – | – | – | – | – |
| image: png-write | 🟢 **0.203** | 🟢 **0.203** | – | 🔴 0.814 | – | – | – | – | – |
| image: jpeg-write | 🟢 **0.133** | 🔴 0.137 | – | 0.136 | – | – | – | – | – |
| image: png-small | 🔴 1.75 | 🔴 1.75 | – | 🟢 **0.82** | – | – | – | – | – |
| json: parse | 🔴 0.209 | 0.161 | 0.0973 | 0.0951 | 0.0581 | 🟢 **0.0353** | – | – | 0.185 |
| json: read | 0.176 | 0.15 | 0.143 | 0.114 | 0.0601 | 🟢 **0.0393** | – | – | 🔴 0.211 |
| json: write | 0.219 | 0.163 | 0.258 | 0.135 | 0.0717 | 🟢 **0.0454** | – | – | 🔴 0.265 |
| log: jsonl | 0.742 | 0.627 | 1.81 | 🔴 14.7 | 0.489 | 🟢 **0.365** | – | – | 0.964 |
| log: text | 0.539 | 0.443 | 1.24 | 🔴 10.9 | 0.355 | 🟢 **0.269** | – | – | 0.782 |
| math: explog | 0.867 | 0.115 | 🔴 1.66 | 0.715 | 0.172 | 0.124 | 0.451 | 🟢 **0.075** | 1.34 |
| math: trig | 0.795 | 0.11 | 🔴 1.41 | 0.539 | 0.178 | 0.164 | 0.433 | 🟢 **0.0841** | 0.918 |
| random: floats | 0.662 | 0.0855 | 🔴 2.27 | 1.44 | 0.195 | 🟢 **0.0573** | 0.443 | 0.0839 | 1.66 |
| random: ints | 1.34 | 🟢 **0.0625** | 🔴 5.86 | 1.58 | 0.228 | 0.117 | 0.799 | 0.101 | 5.55 |
| random: shuffle | 0.284 | 🟢 **0.231** | 🔴 13.9 | 4.74 | 0.879 | 0.515 | 4.55 | 0.875 | 1.99 |
| regex: captures | 0.103 | 0.0863 | 0.222 | 0.104 | 0.108 | 🟢 **0.0825** | 🔴 0.461 | 0.413 | 0.238 |
| regex: ignorecase | 🟢 **0.053** | 0.059 | 🔴 1.15 | 0.0982 | 0.125 | 0.0678 | 0.866 | 0.686 | 0.385 |
| regex: ips | 🟢 **0.1** | 0.106 | 🔴 1.67 | 0.156 | 0.148 | 0.242 | 1.61 | 1.25 | 0.447 |
| regex: replace | 🟢 **0.0886** | 0.0936 | – | 0.177 | 🔴 0.513 | 0.229 | – | – | – |
| terminal: style, 1M | 0.411 | 0.192 | 0.716 | 0.255 | 0.211 | 🟢 **0.158** | 0.63 | 0.452 | 🔴 1.34 |
| terminal: progress, 1M | 0.106 | 0.0702 | 0.42 | 0.201 | 0.09 | 0.0859 | 0.368 | 🟢 **0.0281** | 🔴 0.571 |
| time: format | 0.127 | 🟢 **0.107** | 🔴 1.52 | 0.396 | 0.287 | 0.16 | 1.03 | 0.282 | 1.18 |
| time: now | 0.504 | 🟢 **0.358** | 🔴 2.03 | 0.661 | 0.7 | 0.524 | – | – | 1.42 |
| time: parse | 0.271 | 🟢 **0.143** | 🔴 4.26 | 0.545 | – | – | – | – | 3.81 |
| unicode: case | 0.164 | 🟢 **0.0988** | 0.177 | 0.309 | 0.164 | 0.138 | – | – | 🔴 0.323 |
| unicode: count | 🔴 0.81 | 🟢 **0.144** | 0.754 | 0.257 | – | – | – | – | – |
| unicode: nfc | 0.134 | 🟢 **0.0978** | 0.335 | 0.177 | 0.104 | 0.133 | – | – | 🔴 1.05 |
| vector: particles, 40k x 20 | 0.229 | 🟢 **0.0172** | 0.702 | 0.622 | 0.101 | 0.068 | 🔴 1.47 | 0.091 | 0.935 |
| vector: transform, 200k x 20 | 0.779 | 🟢 **0.0261** | 0.809 | 0.637 | 0.0765 | 0.0394 | 0.39 | 0.0468 | 🔴 1.17 |
| window: shapes, 20 frames | 0.0382 | 🟢 **0.0233** | – | 0.283 | 0.0985 | 0.052 | 0.598 | 0.0834 | 🔴 0.777 |
| window: sprites, 20 frames | 0.0489 | 🟢 **0.0334** | – | 0.345 | 0.116 | 0.0911 | 1.4 | 0.108 | 🔴 2.82 |

## Modules run from source: peak memory, MB

| | Fledge interp | Fledge run | Python | PHP | Node.js | Bun | Lua | LuaJIT | Ruby |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| audio: tones | 10.4 | 14 | – | 21.4 | 🔴 63.5 | 28.1 | 🟢 **5** | 16.1 | 45 |
| audio: mix | 🟢 **32** | 35.5 | – | 🔴 188.6 | 68.8 | 43.7 | 79.4 | 73.9 | 60.1 |
| c: add | 9.9 | 12.1 | 13.7 | 🔴 20.6 | – | 19.3 | – | 🟢 **5.3** | 17.7 |
| c: text | 9.9 | 12.1 | 13.5 | 20.4 | – | 🔴 29.8 | – | 🟢 **5.3** | 17.8 |
| cli: help | 🟢 **10.2** | 13.7 | 16.4 | – | – | – | – | – | 🔴 18.4 |
| cli: parse | 🟢 **11** | 14.1 | 14 | – | 🔴 49.6 | 25.8 | – | – | 18.2 |
| collections: counter | 14.6 | 18.3 | 21.9 | 28.7 | 🔴 54.8 | 33.1 | 7.9 | 🟢 **7.6** | 21.8 |
| collections: deque | 96.6 | 🟢 **46.9** | 🔴 257.3 | 213.9 | – | – | – | – | 84.3 |
| collections: heap | 23.2 | 🟢 **18.8** | 🔴 54.5 | 37.5 | – | – | – | – | – |
| collections: lru | 26.3 | 🟢 **18.6** | 🔴 28.2 | 25.3 | – | – | – | – | 21.5 |
| collections: set | 21.2 | 25 | 78.5 | 58.8 | 85.7 | 🔴 95.7 | 26 | 🟢 **19.3** | 45.3 |
| collections: sorted_map | 🔴 31.6 | 🟢 **21.3** | – | – | – | – | – | – | – |
| config: env | 45.2 | 47.1 | 44.2 | 67.4 | 🔴 121.8 | 103.6 | 🟢 **40** | 44.9 | 84.1 |
| config: toml | 48.6 | 54.1 | 🟢 **48.1** | – | – | 🔴 76.1 | – | – | – |
| csv: parse | 262.7 | 🟢 **224.9** | 455.2 | 492.5 | – | – | – | – | 🔴 659.6 |
| csv: stream | 🟢 **10.9** | 13.8 | 11.5 | 🔴 20.3 | – | – | – | – | 18.5 |
| csv: write | 🔴 302.3 | 71.3 | 69 | 79.6 | – | – | – | – | 🟢 **51.6** |
| encoding: base64 | 🟢 **117.2** | 121 | 117.9 | 127 | 🔴 151 | 120.6 | – | – | 124.7 |
| encoding: hex | 🟢 **138.5** | 142.4 | 139.2 | 148.5 | 172.5 | 141.9 | – | – | 🔴 178 |
| encoding: numbers | 🟢 **55.8** | 59.8 | 🔴 1096.1 | 372.6 | 93.2 | 62.6 | 330 | – | 63.1 |
| fs: copy | 🟢 **11** | 15 | 13.5 | 25.3 | 🔴 50.1 | 37.6 | – | – | – |
| fs: walk | 🟢 **10.8** | 15.1 | 11.2 | 25.2 | 🔴 52.8 | 23.6 | – | – | 19.4 |
| image: png-read | 🟢 **80** | 83.2 | – | 🔴 102.1 | – | – | – | – | – |
| image: jpeg-read | 🟢 **56.5** | 59.4 | – | 🔴 68.1 | – | – | – | – | – |
| image: resize | 🟢 **70.8** | 73.8 | – | 🔴 82.6 | – | – | – | – | – |
| image: png-write | 🟢 **105.6** | 108.2 | – | 🔴 168.2 | – | – | – | – | – |
| image: jpeg-write | 🟢 **67.9** | 71.4 | – | 🔴 80.2 | – | – | – | – | – |
| image: png-small | 🟢 **103.1** | 106.4 | – | 🔴 168.1 | – | – | – | – | – |
| json: parse | 77.1 | 81.7 | 57.4 | 91.9 | 🔴 97.6 | 🟢 **39.7** | – | – | 71.2 |
| json: read | 🟢 **35.8** | 42.4 | 58.2 | 92 | 🔴 97.8 | 50.1 | – | – | 97.7 |
| json: write | 🟢 **44.8** | 51.4 | 73.6 | 104.5 | 🔴 113.2 | 65.5 | – | – | 109.5 |
| log: jsonl | 🟢 **12.7** | 21.4 | 14.9 | 64.9 | 🔴 88.1 | 65 | – | – | 19.2 |
| log: text | 🟢 **12.8** | 21.2 | 14.6 | 42.4 | 🔴 69 | 47.8 | – | – | 19.2 |
| math: explog | 9.8 | 12.6 | 11.3 | 20.3 | 🔴 46.9 | 16.8 | 🟢 **4.6** | 5.3 | 17 |
| math: trig | 9.8 | 12.6 | 11.2 | 20.5 | 🔴 46.8 | 16.1 | 🟢 **4.6** | 5.3 | 17.1 |
| random: floats | 10 | 14.6 | 11.5 | 20.3 | 🔴 46.6 | 15.6 | 🟢 **4.5** | 5.3 | 17 |
| random: ints | 10 | 14.7 | 11.5 | 20.5 | 🔴 46.8 | 15.8 | 🟢 **4.5** | 5.3 | 17.3 |
| random: shuffle | 🟢 **48.4** | 53.4 | 🔴 394.2 | 173.1 | 120.4 | 139.1 | 149.1 | 133.3 | 129.4 |
| regex: captures | 131.8 | 🟢 **112.9** | 🔴 303 | 138.4 | 237.8 | 145.1 | 153.5 | 293.5 | 133.7 |
| regex: ignorecase | 🟢 **107.6** | 111.1 | 303 | 117.7 | 237.7 | 118.2 | 196.9 | 🔴 389.8 | 123.1 |
| regex: ips | 🟢 **107.6** | 111.1 | 🔴 303.1 | 117.7 | 237.7 | 143 | 153.5 | 293.4 | 156.3 |
| regex: replace | 🟢 **199** | 202 | – | 🔴 302.1 | 237.7 | 214.7 | – | – | – |
| terminal: style | 10.3 | 12.7 | 12.5 | 20.7 | 🔴 62.2 | 41.2 | 🟢 **4.5** | 5.3 | 17.7 |
| terminal: progress | 10.3 | 12.7 | 12.6 | 20.6 | 🔴 46.5 | 36.6 | 🟢 **4.5** | 5.3 | 17.3 |
| time: format | 🔴 48.2 | 12.9 | 11.2 | 20.3 | 47.3 | 30.6 | 🟢 **4.5** | 5.3 | 17.7 |
| time: now | 🟢 **9.8** | 12.7 | 11.1 | 20.5 | 🔴 47 | 15.6 | – | – | 17.3 |
| time: parse | 🟢 **11.1** | 15.8 | 13.3 | 🔴 114 | – | – | – | – | 18 |
| unicode: case | 58.5 | 61.7 | 🔴 179.6 | 🟢 **52.3** | 108.3 | 92.5 | – | – | 81 |
| unicode: count | 🟢 **26.8** | 29.8 | 🔴 69.2 | 36.7 | – | – | – | – | – |
| unicode: nfc | 🟢 **44.8** | 48.1 | 🔴 152 | 83.9 | 133.5 | 92.7 | – | – | 53.6 |
| vector: particles | 🟢 **13.2** | 16.3 | 25 | 31.6 | 🔴 130.6 | 52.9 | 46.4 | 51.4 | 24.6 |
| vector: transform | 🟢 **16.4** | 18.2 | 44.2 | 46.1 | 🔴 106.7 | 35.2 | 40 | 40.9 | 33.9 |
| window: shapes | 🟢 **14.3** | 19 | – | 26.3 | 51 | 37.1 | 41.2 | 37.4 | 🔴 73.4 |
| window: sprites | 🟢 **14.3** | 18.7 | – | 26.1 | 49.4 | 24 | 41.2 | 37.4 | 🔴 73.4 |

## Calls of C functions from source, nanoseconds a call

| | Fledge interp | Fledge run | Python | PHP | Bun | LuaJIT | Ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| c: add | 15.9 | 1.4 | 320.6 | 54.4 | 10.8 | 🟢 **0.3** | 🔴 934.8 |
| c: text | 26.3 | 13.9 | 210.8 | 50.5 | 28.8 | 🟢 **1.3** | 🔴 1098.3 |

## Larger program (logscope), all threads

Reads 361 MB of logs with bench/flagship. Best of 5 times, median memory. Rust and Go build their own SQLite, C# takes the one of its package. Java, Kotlin, Swift and Zig are left out: they need .jar files or libraries of the system.

| | Fledge release | Fledge fast | Rust | Fledge run (JIT) | Fledge interp | C# | C# AOT | Go |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| time, seconds | 1.47 | 2.25 | 0.856 | 2.43 | 2.23 | 🔴 2.98 | 2.41 | 🟢 **0.822** |
| peak memory, MB | 542 | 624 | 🟢 **436** | 645 | 🔴 2657 | 1903 | 1531 | 1065 |

## Larger program (logscope), 1 thread

| | Fledge release, 1 thread | Rust, 1 thread | C#, 1 thread | C# AOT, 1 thread | Go, 1 thread |
|---|---:|---:|---:|---:|---:|
| time, seconds | 3.08 | 🟢 **1.68** | 🔴 5.89 | 2.55 | 5.1 |
| peak memory, MB | 512 | 🟢 **369** | 🔴 1892 | 1528 | 894 |

## Larger program (logscope): build time, seconds

Best of 2.

| | Fledge | Rust | C# | C# AOT | Go |
|---|---:|---:|---:|---:|---:|
| check only | 🟢 **0.0364** | 🔴 0.264 | – | – | – |
| fast / debug build, clean | 🟢 **0.137** | 🔴 2.28 | 1.08 | – | – |
| fast / debug build after a change of one function | 🟢 **0.148** | 🔴 1.21 | 0.847 | – | – |
| release build, clean | 3.55 | 🔴 40.1 | 🟢 **1.08** | 5.44 | 32.7 |
| release build, clean, dependencies already built | 3.55 | 🔴 6.13 | 🟢 **1.08** | 5.44 | 1.43 |
| release build after a change of one function | 1.37 | 🔴 6.11 | 🟢 **0.849** | 5.15 | 1.47 |

## Larger program (logscope): lines of source

| | Fledge | Rust | C# | Go |
|---|---:|---:|---:|---:|
| lines | 770 | 829 | 🟢 **476** | 🔴 883 |
