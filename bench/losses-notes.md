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
- **llm.stream, peak memory.** A loop that calls a function value cannot free its rounds: the function may keep
  what the round made in data from outside (src/fast.rs counts every call of a function value as keeping). Freeing
  them needs to know where a closure stores, or to run it in the region it was made in; not in 1.0.
- **Parallel: mandelbrot, spectralnorm, fannkuchredux.** The programs are the plain C ports in bench/public/clbg; the
  Rust and C entries are the published SIMD ones (8 pixels or 2 doubles at a time). Fledge's speedup with threads is
  the same as theirs (mandelbrot 18x at 28 threads), so the gap is the one at 1 thread. Fledge has no vector types
  in scalar loops yet.
- **Parallel: wcount at 1 to 8 threads (5.62 s against C's 2.55 at 1).** Each part counts its words in a map of its
  own, and the maps are joined at the end; C and Zig hash into one fixed table with a hand-written hash. From 16
  threads Fledge is level (1.20 against Swift's 1.04 is the best).
- **hist (0.77 s against Rust's 0.62).** `atomics` are sequentially consistent by spec/concurrency.md; Rust's
  `fetch_add(Relaxed)` is the same instruction on ARM, so the gap is the loop around it, under heavy contention
  on 1024 bins. On one thread Fledge is 14 times faster than either parallel version.
- **ptree, peak memory (144 MB against Rust's 25).** A node is 36 bytes against Rust's 16 (the layout of structs
  in the core), and each thread builds in 1 MB loan chunks that are reused but stay partly filled. Not a matter of
  the parallel runtime.
- **psort, peak memory (575 MB against Rust's 194).** The sort of a long int array is a radix sort into a second
  buffer of the same size, which Rust's in-place pdqsort does not need.
- **Parallel, scripting, peak memory against Lua (12 MB against 1.5).** The interpreter and the JIT start with the
  compiler in memory (about 7 MB before the program runs); Lua's whole VM is a few hundred KB.
- **pipe and psum, peak memory (1.8-1.9 MB against 1.5-1.7).** One 16 KB page of stack and the thread-local state
  for each worker; within a few pages of Rust.
- **jobs ecs, peak memory (16.2 MB against C++'s 15).** The 16 components are 12.8 MB in every language; the rest is
  the workers' stacks and the graph. Not investigated further.

### I/O modules: 21 December

Measured on the M3 Ultra under load 8 to 15 from other agents (sqlite, zip, crypto, fs, process, mail, websocket,
llm, postgres on main e18b25d9). Each item says what the other program does differently.

- **http server against Zig.** Every server gets one thread (`--threads 1`), but Zig's std.http.Server starts a
  thread for each connection, so with 64 connections it uses more than one core. Fledge's one thread spends over 90%
  of its time in `recvfrom`, `sendto` and `kevent` (`sample` of the hello test). "CPU per request" compares the cost
  of each server, and there Fledge ties or wins.
- **TechEmpower db, queries, fortunes, updates against axum.** The Fledge server spends most samples in `poll`,
  waiting for PostgreSQL: one query at a time on each of its 56 connections. axum's tokio-postgres pipelines the
  queries of many requests on one connection. More HTTP threads did not help (61,000 against 64,000 requests a second
  for db). The server's memory is a win (36 MB against axum's 45).
- **http client, memory.** The C entry is `curl -o /dev/null`, which keeps no byte of the body. The Fledge program
  keeps each 64 MB answer as a text, as the Rust, Go and Zig programs do.
- **mail.** Fledge and C both send with the system's libcurl: 5.6 MB against C's 4.8 MB for 2,000 messages; the
  difference is there after the first message and stays flat, so it is the runtime, not mail. Rust's lettre does
  not use curl (2.1 MB). 200 messages: 0.032 s against C's 0.025 s, the start of the program and of curl; at 2,000
  messages Fledge is first (0.163 s, C 0.205).
- **llm stream, memory.** Each line of the stream calls the program's `on_text`. The memory planner does not know
  what a function value keeps (src/fast.rs, `EK::CallFn`), so a loop that calls one frees nothing until it ends:
  125 MB against Rust's 9.2. The same loop without the callback stays under 2 MB. The fix is in the planner, not in
  std/llm.fdg. With 2,000 requests, 5.8 MB against Rust's 3.5 (reqwest without curl); C with curl takes 15.7.
- **zip decompress and archive, memory.** Decompress writes the data straight into its text (70 MB, was 107). The
  rest is `split(text, "\" 404 ")` in the program, which copies the 32 MB text into pieces; C counts matches in
  place. The archive program reads the whole 32 MB log to pack its first 8 MB (64 MB); C reads 8 MB (15 MB).
  Archive time: 0.115 s against C's 0.109, the same zlib and libzip.
- **fs walk and copy, memory.** `fs.walk_info` returns all 20,000 paths with their details as one array (7.3 MB);
  nftw in C and Rust's walkdir look at one entry at a time and keep nothing. The copy program then lists the copy
  with `fs.walk` (8.2 MB against Rust's 3.0). Copy itself is a clone of the folder on macOS (1.3 s, Rust 3.3); Bun
  clones too (1.07 s), and its program does not list the copy.
- **crypto sign and password.** Fledge and C use libsodium; Rust uses ed25519-dalek (1.24 s against 1.62 for sign)
  and the argon2 crate (1.18 against 1.25 for password). The owner decided against cryptography of our own
  (21 December). Encrypt now ties C (0.254 s against 0.250): the runtime keeps freed blocks of 2 MB for the next
  round instead of new pages from the OS.
- **sqlite query.** 0.109 s against Swift's 0.066 and C's 0.097, after connections stopped taking SQLite's own mutex
  (it was 0.19); insert now ties Zig (0.069 against 0.066). Swift uses the SQLite of macOS, C and Fledge Homebrew's
  3.55; C with SQLITE_OPEN_NOMUTEX takes 0.073. The rest is a `[Value]` with a copy of the name for each row.
  Memory: 4.6 to 4.8 MB against C's 4.3 to 4.7, the runtime.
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
- **Interpreters.** `fledge run` holds the compiler and its code in the process: 6-12 MB where Lua takes 1.5 MB,
  and its times include compiling (math 0.093 s against LuaJIT's 0.070, json parse 0.063 against Bun's 0.035).
- **Size of the source.** The programs are scripts since 21 December (spec/short.md): 2 lines and 6 to 14 tokens
  fewer each. Ruby, Python, PHP and JS still need fewer for most tasks: closing braces take a line each, a module
  needs `use`, and a sum over items is a loop where Ruby has `users.sum { |u| u["age"] }`.
