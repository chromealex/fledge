## Why some rows are not won

Written by hand in bench/losses-notes.md; bench/losses.py adds it to the end of LOSSES.md.

### What to measure again

These examples refer to the tables checked on 20 December, before the final run.
The ratios above describe the values shown on the pages. A cause still needs a controlled test unless noted.

- **Ten programs.** Java's 0.793 and 0.838 are KB of a JAR without the JVM. Fledge's 52 KB includes a native
  runtime. These are size losses. Times in seconds are 0.393 against Java's 0.688 for fib and 0.157 against
  0.207 for sieve. Go takes 0.152 and tuned ARM assembly 0.118 for sieve. Rerun on a steady clock.
- **Concurrency.** In the public Hanabi sieve, 1,000 filters occupy 1,000 OS threads. The 31.9 s against Go's
  0.0503 s includes scheduling and channel handoffs. In the 20 December parallel pipe run, Fledge release took 0.289 s
  at 28 workers, Go 0.643 s and Rust 0.861 s. In the separate paired runs at one worker, Fledge fast
  used more process CPU time than Go. See the [channel measurements](https://github.com/chromealex/fledge/blob/e9280ec823631167fb4d95089122347df672369d/bench/parallel/pipe-cpu.json).
- **Build.** A release build goes through the C compiler. Each changed unit can include runtime code.
  On minidb one edit cost 398 ms against C's 123 ms. Compare clean, cached and one-file builds separately.
- **HTTP.** Compiled JSON latency at p99 is 0.98 ms against Zig's 0.65 ms. Check the same request mix,
  load and concurrency before attributing a difference to the server.
- **Memory.** The logscope comparison uses materialized data. Compare streaming readers separately.
  In the public trees test Fledge uses regions and the C entry frees nodes individually. Measure retained objects as well as RSS.
- **Sources.** Rosetta compares one Fledge answer to medians of other submissions. MultiPL-E counts completions.
  Neither tests the same source as a module's lines and tokens. Recount after formatting before claiming a change.
- **Images.** The PNG ratios compare different encoder searches and compression levels. Rows with a range
  need individual picture sizes. The RGB and RGBA tables are separate comparisons.
- **GPU.** Direct Metal takes 0.159 ms on reduce against GLSL's 0.152 ms. The summary repeats the shader table.
  GPU times for the revised real shader ports are pending. Compare identical outputs before timing.
- **Embedding.** A host call enters the runtime, checks limits and keeps returned copies alive across the boundary.
  Measure both directions, including calls with texts. Keep JIT, interpreter and Lua results separate.

The public suites include runs under load. Some Ruby runs used Rosetta. The historical inlining table includes
an earlier encoding program. Its release column after inlining is counted separately from newer module rows.
No reason is inferred from a ratio alone. Recheck unresolved rows after the final run.

### Measurements that separate the causes

**matrix multiply, ASM ARM opt.** The gap has two parts, separated with variants of the same program (M3 Ultra,
best of 15 interleaved runs, 19 December 2026, load 27; all print the same sum):

| variant | rounding | seconds |
|---|---|---:|
| asm opt: 4 x 8 elements of `c` kept in registers, `k` innermost | fused multiply-add | 0.032 |
| the same asm with `fmul` and `fadd` | exact | 0.049 |
| C with the same blocks written by hand, `clang -O3` | fused | 0.031 |
| C with the same blocks, `clang -O3 -ffp-contract=off` | exact | 0.052 |
| the C program of the table, `clang -O3` | fused | 0.076 |
| the C program of the table, `clang -O3 -ffp-contract=off` | exact | 0.076 |
| Fledge release | exact | 0.077 |

- `clang -O3` joins a multiplication and an addition into one fused instruction on ARM by default, so the C and C++
  rows of the table have it. In the plain loop it changes nothing: each step waits for loads and stores of `c`.
- Keeping a block of `c` in registers is worth about 1.5x with exact rounding. Only on top of that does fusing
  help, another 1.6x.
- Fledge rounds each operation, so that a program prints the same in every mode and on every machine, and has no
  switch for fusing. With exact rounding even the hand-written asm needs 0.049 s, so this row cannot be won; about
  0.05 s is the goal of the loop optimisation that is being worked on (branch claude/loop-blocking).

**collatz, ASM ARM opt.** The asm does all halvings in a row at once (count the trailing zeros, shift), an algorithm
other than the one in the source of all the other languages. Fledge ties with Rust, C and C++.

**sieve, ASM ARM opt.** The asm splits the loop by hand and counts with vector code. In the ARM table Fledge beats C, C++ and Rust. Go is faster in the wider table.

**words, C.** The C program does less than the other languages' versions, which the README notes: it writes the text
into one buffer, while the others make a text for each of the 3 million words and join them. Fledge is the fastest of
those that do. Unofficial numbers of 19 December (M3 Ultra, load 45, best of 15 interleaved runs):

| variant | seconds |
|---|---:|
| C, the program of the table | 0.088 |
| Fledge, the program of the table | 0.166 |
| the same, with the text written directly, as in C | 0.126 |
| the same two with `split` in a `for` that makes no array (claude/memory-footprint) | 0.149 and 0.109 |

The last line is provisional: that commit (4f879829) has a memory error and is being corrected.

Written as in C the row would still be lost, so the program stays the same as in Rust and Go. What is left in that
variant, measured inside the program: making the text 35 against 26 ms, counting 63 against 54, sorting 7.5 against 2.7.

### Program size

Since 21 December 2026 sizes of built programs are compared in pages of 16 KB (owner's choice; bench/marks.py, bench/losses.py): the small programs below now tie with C, since both take three pages. Since the same day Fledge release in these tables is built with `--shared-runtime` (owner's choice): the runtime
and the C of the standard modules are in a library next to the program and are not counted, as the C library of the
system is not counted for C. C#, Java and Kotlin are measured with the runtime they need (jlink image, self-contained .NET) and compared with
"Fledge static", the usual release build. What follows explains the exact sizes of static builds.

Measured 21 December 2026 on main with the three size changes of that day (M3 Ultra, macOS 15.6, `ls -l`, KB of 1,024 bytes).

**Small programs against C and hand-written assembly** (README fib, sieve, matmul, n-body, collatz, pipeline; modules c,
math, random floats and ints, time now, collections deque and set). A program on macOS is made of 16 KB pages. C's fib is
one page of code, one page for the addresses of the functions it imports from libSystem, and 0.7 KB of tables for the
loader: 32.7 KB. Fledge's fib is now the same two pages and 2.7 KB of tables: 34.7 KB (52 KB on 18 December, 73 KB on
main of 20 December). A tie needs 33.7 KB. The tables hold one entry for each imported function: C's fib calls
`printf`, the Fledge runtime 43 functions (the stack of the signal handler that turns endless recursion into FDG1009,
errors as JSON, the buffer of stdout, the block of each thread). Each costs about 48 bytes, so a tie needs about 22
fewer. Most of them are stdio; writing stdout without stdio would change the order of output against C code of the
program that prints with `printf`. Not done for 1.0. What was done: the runtime is compiled into a program of one unit
(clang drops what the program never reaches, 18-22 KB), thread-local state and locks no longer need a page of writable
data (16 KB), and release builds have no local symbol names (1.7 KB).

**Larger programs** (README words, trees, sort, text; modules random shuffle, encoding, time format and parse,
collections heap, lru, sorted_map and counter, crypto, zip, fs, vector, audio, window, terminal, sqlite, postgres, mail,
http, llm). Their code is more than the first 16 KB page: maps, texts, sorting and the C of the module (deflate, SHA,
SQLite's client, HTTP). Each further 16 KB of code is a page; C uses the same work from libSystem or a shared library
that the size does not count. Now words 51.4 KB against C's 33, sort 68.2 against 32.9, zip compress 87 against 34.

**Bytecode and managed code** (README rows 403-412; modules regex, http server, sqlite, json, collections): Java's
0.8-4 KB and C#'s 4.5-31 KB are class and DLL files without the JVM or .NET runtime they need (see the note
"Ten programs" above). No native program can be that small.

### Rows of the core (compiler, generated code, tokens): 21 December

Measured on the M3 Ultra, best of 7 to 15 interleaved runs, load 10-30; numbers are of that day.

- **generics, binary search (0.209 s against C's 0.128).** Fledge checks `lo+hi` for int overflow, as every int
  addition; C and Rust index with `size_t` and check nothing. The same Fledge loop without the check takes
  0.16-0.19 s. Leaving the check out needs a proof that `lo+hi` fits, which takes relations between variables
  (`lo <= hi < len`), not ranges of one; that analysis is not in 1.0.
- **generics, Stack[T] (0.19 s against C's 0.115).** The copy when the stack grows is gone (pages are moved on macOS
  since 75166c07, 0.22 -> 0.19). What remains: each round frees its memory (`tn_release`), and every push reads the
  array header and the thread-local state; C keeps both in registers.
- **math, sin and cos.** Fledge calls `sin` and `cos` by name so that clang cannot join them into `__sincos_stret`,
  whose last bit can differ: a program prints the same in every mode. explog is a tie with C (0.087 against 0.085).
- **Small programs, peak memory (1.19 MB against 1.12-1.16).** fib, collatz, nbody and `c add` of Fledge, C and the
  ARM assembly measure 1,184-1,216 KB each, one or two 16 KB pages apart, and the order changes from run to run.
- **c, text (Fledge 0.28 s against C's 0.27).** Each call copies the text to make it end in a 0 byte and frees the
  round; a literal that already ends in 0 could be passed as it is, which `__builtin_constant_p` does not see across
  the units of a release build.
- **Embedding, host to script (about 100 ns a call against Lua's 22).** A call enters the runtime: thread-local
  state, the lock of the host, the limits of steps and memory, `setjmp` for errors, and the region of the call. The
  calls from the script to the host win (67.7 against 41.3).
- **Tokens, nbody (851 against Go's 779 and Kotlin's 815).** Go and Kotlin write the five bodies without field
  names (`{0, 0, 0, ...}`, `Body(0.0, ...)`); a Fledge struct literal names every field. A constructor function
  `body(x, y, ...)` gives 809 tokens, but the bodies are then no longer literals of one array and the run takes
  0.158 s instead of 0.127 (src/cache.rs), so the program keeps the literals.
- **Tokens, Rosetta Code.** Each other column is the median of several solutions, often a one-liner with a library
  call (Python's `math.gcd`, `sorted`, slices). Fledge (one plain solution) wins 4 rows and is the shortest in total
  against Rust, Go, C, JavaScript and Lua, and against Python (1,249 against 1,580).
- **Tokens, MultiPL-E.** The completions are what a model wrote from SPEC.md before the short forms existed; writing
  them again by hand would no longer measure the model. They need a new run of the same agents.
- **Parallel: mandelbrot at 4 to 28 threads (0.628 s against Rust's 0.582 at 4, 0.13 against 0.121 at 28).** The
  SIMD port is level at 1 thread (2.33 against 2.31) and uses the same CPU time at 28 (2.63 against 2.61 s), so the gap
  is in how the 16000 rows are spread: 8 parts a thread, and the last part of a row range waits alone. Parts of about
  100 us for costly items are on branch claude/par-parts-1797939328, to be measured on a quiet machine.
- **Parallel: SIMD ports, tokens (mandelbrot 714 against C's 329, fannkuch-redux 877 against Swift's 387).** The
  ports with vectors (fdg/*-simd.fdg) are longer than the plain ones; the shortest rival programs do not use vectors.
  fannkuch-redux in `fledge build` (Cranelift) runs the plain port: there a u8x16 is 16 separate numbers, 3.6 times
  slower than the plain port; vector registers in Cranelift are work for 1.1.
- **Parallel: wcount at 1 to 8 threads (3.96 s against C's 2.55 at 1, 1.49 against 1.14 at 4).** Each part counts
  its words in a map of its own, and the maps are joined at the end; C and Zig hash into one fixed table with a
  hand-written hash. A lookup in Fledge's map misses the cache three times against C's two; the core is rebuilding
  map. From 16 threads Fledge is level.
- **jobs hist (0.569 s against rayon's 0.482 at 28 threads).** `atomics` are sequentially consistent by
  spec/concurrency.md; Rust's `fetch_add(SeqCst)` is the same ldaddal instruction on ARM. On 1 thread Fledge is
  faster (0.040 s), at 4 threads too (0.90 against 1.06). At 28 threads Fledge spends about 12% more CPU time (8.7 s
  against 7.8) in the same instruction under contention on 128 cache lines; the result depends on which cores the
  threads share lines with. Calling the add inline instead of through the runtime gave nothing. Unresolved.
- **ptree, peak memory (88 MB against Rust's 21).** A node is 16 bytes and each `Tree?` in it 16 more, a block of
  its own; Rust needs 8 bytes a node. The rest is what stays unused in the chunks of each thread (256 KB since
  22 December, 110 MB before). A `T?` kept as a pointer is being worked on.
- **psort, peak memory.** Even with Rust since 22 December (194 MB): long arrays of numbers are sorted in place.
- **sort, peak memory (79 MB against C's 24): not for 1.0.** C keeps `char name[16]` inside the struct, 24 bytes a person,
  and sorts them in place. Fledge has a pointer to each person, the person and its text: 40 bytes, and as many again
  for the keys while it sorts. Sorting in place with 8 bytes a person was tried on 22 December: 55 MB, but 0.31 s
  instead of 0.07. A tie needs structs and short texts inside the array, while structs are shared by reference.
- **binarytrees 21, peak memory (472 MB against C's 139; 9960 MB until 22 December): not for 1.0.** Until
  22 December a loop in a part of `parallel for` did not use the chunks again that its rounds gave back. What is left:
  a node takes 32 bytes with its two `Node?`, C's 16, and the largest trees of several depths live at the same time.
- **Parallel, scripting, peak memory against Lua (10-22 MB against 1.5-2.5).** The interpreter and the JIT start
  with the compiler in memory (about 7 MB before the program runs, more since the simd module); Lua's whole VM is a few
  hundred KB. Loading the compiler lazily is core work.
- **ptree in `fledge run` (0.097 s against Bun's 0.037 at 1 thread).** `parallel { }` sets up a catch for each
  of its lines so that an error reads the same on every thread; at 16 levels that cost is most of the run. Bun's
  Promise.all has no such step.
- **Parallel: mandelbrot, peak memory at 28 threads (35.4 MB against C's 1.1).** The picture of 16000 x 16000 bits is
  32 MB. Fledge keeps it until the end, as C++, Rust, Go and Swift do (33-36 MB); the C program writes each row as soon
  as it is done. Winning the row would need another algorithm in the Fledge port, and every language runs the same one.
- **Parallel: spectralnorm, utree, fannkuch-redux, pipe, peak memory (2.9-5.1 MB against 1.5-3.1).** One 16 KB stack
  page, thread-local state and loan chunks for each of 28 workers; a few MB in all.
- **Are We Fast Yet, compiled: DeltaBlue and Havlak, peak memory (44.5 MB against C++'s 25.9; 398 against 38.1).** Both
  build large graphs of objects with optional links (`T?`), and a `T?` of a struct is a block of its own next to the
  object. A `T?` that is a pointer, null for `none`, is a step of compact objects that went to 1.1 on 22 Dec
  (release-1.0-rev2/ROADMAP-1.0.md); these rows wait for it.
- **Are We Fast Yet, compiled: Towers, peak memory (4.1 MB against C++'s 1.7).** Each of the 6,000 runs makes a new
  `piles` array and 13 disks, which helper functions move between the piles. C++ deletes the old disks, and the other
  languages collect them. Fledge frees by regions: a store into older data frees the value it replaces only when
  nothing else can hold it, and the disks are shared between piles while they move, so each run keeps about 0.5 KB.
  Freeing them needs proof that nothing outside the old piles reaches them (ownership of a linked structure), or a
  collector for the rounds of a loop. Both wait for 1.1.
- **pipe and psum (threads table), peak memory (1.7-2.1 MB against 1.6-3.1).** One 16 KB page of stack and the
  thread-local state for each worker; within a few pages of Rust. psum time in the threads table (0.146 against
  std::thread's 0.137 s) is within the load of that run.
- **jobs ecs, peak memory (16.2 MB against C++'s 15).** The 16 components are 12.8 MB in every language; the rest is
  the workers' stacks and the graph. Not investigated further.

### I/O modules: 21 December

Measured on the M3 Ultra under load 8 to 15 from other agents (sqlite, zip, crypto, fs, process, mail, websocket,
llm, postgres on main e18b25d9). Each item says what the other program does differently.

- **http server against Zig.** Every server gets one thread (`--threads 1`), but Zig's std.http.Server starts a
  thread for each connection, so with 64 connections it uses more than one core. Fledge's one thread spends over 90%
  of its time in `recvfrom`, `sendto` and `kevent` (`sample` of the hello test). "CPU per request" compares the cost
  of each server, and there Fledge ties or wins.
- **TechEmpower db and fortunes against axum (58,000 and 58,000 requests a second against 106,000 and 102,000,
  24 December, quiet machine).** Since 23 December a handler that waits for PostgreSQL no longer holds its thread
  (267ec3d9: each request in a coroutine, libpq non-blocking), so up to 56 queries are out at once instead of 28; the
  figures did not move (61,000 and 59,000 before). So the thread was not the limit. axum runs one single-thread
  runtime a core, each with one connection that carries the queries of all its requests in one pipeline; Fledge sends
  each request's query on a connection of its own and waits for its answer. What is left to try (1.1): the queries
  of the requests of one thread together on one connection, in pipeline mode. Queries and updates are wins since
  22 December (`postgres.rows_many`: the 20 queries of a request in pipeline mode, a Sync after each, as axum's
  tokio-postgres does them). json is a tie since this run (141,400 against 138,200; it was 127,400 against 113,300).
  Memory after the tests is a win: 36.5 MB against axum's 42.9 (24 December 17:57, main 6526dbe7, macOS 27.3.1,
  `bench.py memory 3`, median of 3; runs 36.2-36.7, fast build 36.2-37.1, axum 42.9 each time). Every column now
  runs as two processes, json and plaintext in one and the database tests in the other, as axum's two binaries;
  the figure is the larger one. Before 6526dbe7 a connection waiting for its next request kept a 16 KB read
  buffer, and Fledge took 54.7 MB in one process against 43.0. The requests a second above are from the night
  run, when Fledge ran all tests in one process.
- **mail, llm: won, size left.** With the clients of their own, mail takes 1.7 MB (Rust 2.0) and llm calls 2.6
  (Rust 3.6); llm stream 7.2 MB (Rust 13.7) since the planner frees the rounds of a loop that calls a function value
  that keeps nothing (d60d6e13). Program size stays above C's, which links the system libcurl as a library.
- **zip archive, memory (31 MB against C's 15).** Archive reads only its 8 MB (`fs.read` with an offset) and libzip
  reads the files where they are; C keeps one buffer, while the program holds the 2,000 texts of its files list too.
  Decompress is a win since 22 December (37.5 MB against C's 53): the data goes straight into its text, and
  `len(split(text, sep))` counts the separators without making the pieces.
- **fs copy, memory (3.1 MB against Rust's 3.0) and the interpreters' row.** Since 22 December the program counts
  the copies one by one with `fs.files`, as Rust does with walkdir (it made a list of 20,000 paths: 5.5 MB). What is
  left is removing the copies, which costs macOS about 75 bytes a file of the process's memory, in C's nftw too.
  The copy is a clone of the folder on macOS (1.15 s, Rust 3.42); Bun's 1.07 s against `fledge interp`'s 1.13 is the
  interpreters' row. Walk is a win (1.5 MB, C 1.6, Rust 2.2): `fs.files` gives one entry at a time.
- **crypto sign and password.** Fledge and C use libsodium; Rust uses ed25519-dalek (1.24 s against 1.62 for sign)
  and the argon2 crate (1.18 against 1.25 for password). The owner decided against cryptography of our own
  (21 December). Encrypt now ties C (0.254 s against 0.250): the runtime keeps freed blocks of 2 MB for the next
  round instead of new pages from the OS.
- **sqlite query.** 0.107 s against C's 0.097 (22 December, load 7); Swift now links the same Homebrew SQLite as C and
  Fledge (0.104). The rest is a `[Value]` with a copy of the name for each row. Insert and lookup tie.
- **postgres lookup, memory.** 4.9 MB against Rust's 4.2 (tokio-postgres); C with libpq takes 4.5. Time is a win.
- **websocket, memory with 100 KB messages.** 5.5 MB against Rust's 5.3, the runtime; the times tie (0.383 against
  0.385 s for 100 B, 0.138 against 0.144 for 100 KB).
- **process, interpreters.** `fledge interp` spawns 2,000 processes in 2.49 s against Bun's 1.72; compiled Fledge
  ties Rust (2.45 against 2.48). The interpreter starts each child from a larger process (8.3 MB).

### std modules: 21 December

Measured on claude/win-std and main (M3 Ultra, interleaved runs under the loads of other agents).

- **math explog and trig.** A libm call of std/math stays inside its expression, and `math.sin(x)` with
  `math.cos(x)` of one value is one `__sincos_stret` in every mode (owner's decision of 21 December,
  spec/modules/math.md). The loops are now the same instructions as Rust's: explog 0.0856 s, C 0.0855, Rust
  0.081; trig 0.0875 s, C 0.0872, Rust 0.0843. Both retire the same instructions and Rust takes about 4% fewer
  cycles; loop alignment (16 to 64 bytes) and the deployment target change nothing.
- **points.** The counting loop holds the gap (0.092 s against Rust's 0.077): Apple's clang vectorizes it with
  `ld4` loads of whole points, Rust's LLVM loads x and y in pairs. `-mllvm -enable-interleaved-mem-accesses=false`
  gives the C program's time, still behind Rust; a flag for all release builds needs its own measurements.
- **regex captures.** C uses PCRE2's JIT: 0.034 s against Fledge's 0.047 (Rust 0.050).
- **json parse.** C# AOT's JsonDocument keeps the text and an index into it: 0.028 s and 25.4 MB. Fledge builds
  the values: 0.033 s and 58 MB (Rust 0.070 s, 67.8 MB).
- **collections, memory.** Hash tables are at most half full with linear probing, and arrays grow in the region
  of their loop (spec/memory.md): set 17.2 MB against Rust's 11.5, counter 7.8 against 4.2. Tables filled to 7/8
  gave set 13.2 MB and counter 4.0 MB but 60-75% more time (set 0.061 -> 0.099 s); groups of tags read 8 or 16
  at a time, as in Rust's table, would be needed for that. Deque grows in place since 21 December (24.1 MB,
  C++ 25.7).
- **Size of the program.** Against C's 33 KB the small programs take 34-37 KB: the same pages of code and data,
  and a table of about 45 imported functions of the runtime (signals for the messages of errors, threads) where
  C imports 3. Against Java and C#: KB of class files without their runtimes.
- **Interpreters.** `fledge run` holds the compiler and its code in the process: 6-12 MB where Lua takes 1.5 MB
  (`--interpret`: 2.9 MB for hello since 22 December, 3.2-3.7 with `use time`: it parses and checks before it runs),
  and its times include compiling (math 0.093 s against LuaJIT's 0.070, json parse 0.063 against Bun's 0.035).
- **Size of the source.** The programs are scripts since 21 December (spec/short.md): 2 lines and 6 to 14 tokens
  fewer each. Ruby, Python, PHP and JS still need fewer for most tasks: closing braces take a line each, a module
  needs `use`, and a sum over items is a loop where Ruby has `users.sum { |u| u["age"] }`.

### media modules: 22 December

- **shaders, compile time (4.8-5.2 ms to MSL, 3.7-4.3 to SPIR-V, against naga's 3.8-4.0 for WGSL; 24 Dec, load
  6).** Checking `pbr` takes 0.7 ms and writing its SPIR-V 0.4 ms; most of the rest is starting the `fledge` process,
  which naga's smaller program does faster. A faster start goes to 1.1 (ROADMAP-1.0.md). At load 12 on 21 Dec Fledge
  was ahead; naga gains more from a quiet machine.
- **shaders, GPU time: `reduce` 0.156 ms against hand-written MSL's 0.146, `mandel` 0.343 against Slang through
  SPIR-V's 0.332.** Fledge's MSL of `reduce` is the hand-written one in structure but not in its order of barriers
  and loads; `mandel` is 3.3%, just over the tie line, and the other routes of the same MSL (0.342-0.344) tie. Not
  looked into further before 1.0.
- **terminal style and progress, memory (1.2 MB against C's 1.1, 24 Dec).** The difference is a few 16 KB pages, and an empty program
  (`print(1)`) shows it too: the runtime's own pages, not the work of the module.

### Windows, 1.0 (1 January 2027)

[windows](windows/README.md) is the first measurement of 1.0 itself. Lost rows go to 1.1. What is known about the causes:

- **Run time of programs that often reach thread-local variables** (brainfuck, `Stack[T]`, words). MinGW's gcc reads them through the function
  `__emutls_get_address`. The same generated C built with clang took 3.0 s instead of 27 s in brainfuck, 0.27 s instead of 1.41 s in `Stack[T]` and
  0.113 s instead of 0.183 s in words (a trial with commit 59161f1c).
- **Memory of small programs** (6.5 MB against C's 4.2) and **program size** (about 200 KB against 60). Each program holds the runtime.
- The other losses on Windows have not been looked into one by one.
