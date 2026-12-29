# Embedding Fledge in C

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

libfledge runs Fledge code inside another program. The header is `include/fledge.h`.
A release has it ready in `fledge-embed-TARGET.tar.gz` (Windows: `.zip`): `libfledge.a`, `fledge.h`, the full example
`host.c`, and `EMBED.txt` with the command that builds it on that system, system libraries included.
From a checkout, `cargo build --release` makes `target/release/libfledge.a` (and a shared library next to it), and
`bash examples/embed/build.sh` builds `examples/embed/host.c`. `bash tools/embed_lib.sh OUT` then makes the library
that a release packs: on macOS the code that loading a script runs lies together in it (`tools/fledge.order`), so a
host touches fewer pages of it (bench/embed: 6.3 -> 4.7 MB peak memory in the interpreter).

## Compile and call

```c
char *err = NULL;
fledge_program *p = fledge_compile(source, &err);   // NULL and JSON in err on errors
fledge_value args[] = {fledge_str("hi"), fledge_int(3)};
fledge_value r;
int code = fledge_call(p, "shout", args, 2, &r, &err);
fledge_free_error(err);
fledge_free(p);
```

`fledge_compile` checks the source like `fledge check`. Errors come back as the same JSON.
A program needs no `main`. Every function can be called by its name.

`fledge_call` gives 0 when the call worked, with the value in `*result`.
It gives 1 when there is no such function or the values do not fit it (FDG0005, FDG0006).
It gives 101 for a runtime error, with the same JSON as `fledge run` prints.
A program can be called again after an error.

## Values

| Fledge | kind | field |
|---|---|---|
| `int`, `long` | `FLEDGE_INT` | `i` |
| `f64` | `FLEDGE_FLOAT` | `f`; an int is taken too |
| `bool` | `FLEDGE_BOOL` | `i`, 0 or 1 |
| `str` | `FLEDGE_STR` | `s` and `len`; `len` -1 means up to the first 0 byte |
| `f32` | `FLEDGE_FLOAT` | `f` (EXPERIMENTAL) |
| host struct, `[T]`, handle | `FLEDGE_STRUCT`, `FLEDGE_ARRAY`, `FLEDGE_HANDLE` | see "Game scripts" below (EXPERIMENTAL) |

Only functions that take and give these types can be called (not f32). A function without a result gives `FLEDGE_NONE`.
A text that Fledge gives stays valid until the next call on the same program. It always ends with a 0 byte.
`fledge_call_owned` (EXPERIMENTAL) gives a text that stays yours until `fledge_free_string(r.s, r.len)`.
A negative number of values, values without an address and a text with a bad length are refused with 1 (FDG0006).
Temporary values expire when the call returns. The runtime can reuse their storage.
Across host threads, the embedding API keeps at most one 1 MiB arena block and one table
of 16 array views in its own cache. This is separate from the shared runtime pool.
Calling `fledge_free` while the runtime is idle clears this cache.

## Host functions

```c
static fledge_value setting(void *user, const fledge_value *args, int32_t n) {
    if (strcmp(args[0].s, "colour") == 0) return fledge_str("green");
    return fledge_error("no such setting");
}
fledge_host("fn setting(key: str) -> str", setting, NULL);
```

`fledge_host` adds a function that Fledge code calls like its own. The header says its types in Fledge.
It counts for programs compiled after it. `user` is passed back to every call.
A host function gives `fledge_error(message)` to stop the call with FDG1018, as an unhandled `fail` does.
A text that a host function gives is copied at once.
A host function may call `fledge_call` again, also on the same program; an error there ends only the inner call.

`fledge_reload(p, source, &err)` (EXPERIMENTAL) replaces the functions of a program, also during a call: spec/hot.md.
The new code keeps the limits, host functions and capabilities that the program was compiled with.

## How calls run

Programs run in the interpreter (`fledge run --interpret`), unless the host asks for machine code (below).
One call runs at a time. Calls from other threads wait, even for a different program.
The standard modules leave what the host has set for SIGPIPE as it is.
Calls use at most 1 MB of the caller's stack; `fledge_set_stack` changes that. Deeper recursion stops with FDG1009.
`exit` inside a call is a runtime error (FDG1016). `print` writes to standard output.
A runtime error frees all memory of the call, as a return does.
A bad memory access, in C code that Fledge calls or by a bug in Fledge, ends the host like any native crash: libfledge
installs no handler for it, as that would collide with those of the host. For isolation, run Fledge in a process of its own.
On Windows the system finds no way through the machine code of `fledge_context_jit`: there a crash handler must be a
vectored one (`AddVectoredExceptionHandler`), not `SetUnhandledExceptionFilter` or `__try`.

## Limits

Each limit counts for one call of a program, and 0 means none (the default).
A call that reaches one stops with a runtime error (101), and the program can be called again.

```c
fledge_set_memory(p, 8 << 20);   // bytes the call may hold: FDG1023
fledge_set_steps(p, 1000000);    // steps: FDG1024
fledge_set_time(p, 2000);        // microseconds: FDG1025
fledge_set_interruptible(p, 1);  // let fledge_interrupt stop the calls
fledge_interrupt(p);             // from any thread: stops the call that runs now, FDG1026
uint64_t n = fledge_steps(p);    // steps the last call took; 0 when it counted none
```

- Memory counts all the call holds: texts, arrays, maps, structs. All is freed when the call stops.
- A step is one call of a function or one round of a loop. The same budget stops a call at the same place,
  with the same output, in every run: replays of a game stay the same. Steps of a function may change
  between versions of Fledge.
- Time and `fledge_interrupt` are seen within about 10,000 steps.
- A single built-in (sorting a large array, `sleep`) is not stopped in the middle. Memory limits it.
- A call counts steps only with a limit of steps or time, or after `fledge_set_interruptible`; otherwise
  `fledge_interrupt` does nothing, and the call runs as fast as without limits. Counting costs 3-5% on
  programs made of calls and tight loops (fib, collatz), about 1% over the ten interpreter benchmarks.
  A memory limit costs nothing measurable (bench/embed/limits.py).

`fledge_set_profiling` measures where the calls of a program spend their time: `fledge spec profile`.

## Contexts and capabilities

A context holds host functions and capabilities. Programs compiled in it get them; each has its own limits.
`NULL` is the default context, which `fledge_host` and `fledge_compile` use.

```c
fledge_context *cx = fledge_context_new();
fledge_context_host(cx, "fn setting(key: str) -> str", setting, NULL);
fledge_allow(cx, "read:./data,env", &err);    // gives 1 and JSON in err for a bad list
fledge_program *p = fledge_context_compile(cx, source, &err);
fledge_context_free(cx);                      // p keeps working
```

A program can do nothing outside its memory unless the host grants it, with the capability names of
spec/permissions.md; `"all"` lifts every limit, `"none"` is the start, and each `fledge_allow` replaces the grant
before it. The program's own `allow` lines grant nothing. Use of what needs a missing capability is FDG0018 when the
program compiles, also `use` of a file of the program without `read` (for any path); paths, hosts and names outside
the grant stop the call with FDG1027, and so do `read_input`, `args`, `jobs`, `terminal` and sleeping without
`process`. `spawn` and `parallel` do not run in embedded programs (FDG1027).
Module-level `var` and `let` are refused (FDG0017): the memory of a call is freed when it ends.

## Game scripts

What a game engine needs to replace Lua: its own data seen in place, calls in both directions, objects with
destructors, scripts that wait, and machine code. `tests/embed/script.c` uses all of it; `bench/embed` compares it
with Lua 5.5 and LuaJIT.

Host structs. `fledge_type(c, "struct Unit { x: f32, z: f32, hp: int, alive: bool }")` adds a struct of numbers and
bools to the programs compiled in context `c`, laid out as C lays out its fields in that order; it gives the size,
to compare with `sizeof(Unit)`. Its value is the host's own struct: `fledge_struct(&unit)`, and what Fledge writes
to `u.hp` the host sees. A host function may give one too: `fn unit(id: int) -> Unit`.

Arrays. `fledge_array(items, n)` is a `[T]` of numbers, bools or host structs that lie one after the other;
`fledge_array_ptrs(ptrs, n)` one of host structs or texts by their addresses. The items stay where they are: the
script reads and changes the host's memory. `push` onto such an array moves it into Fledge's memory first.
What Fledge gives as a result (`-> [int]`, `-> Unit`) is a copy, valid until the next call on the program; what it
gives to a host function is its own memory, valid while that runs (structs of an array then by address, `i` 1).

Handles. `fledge_handle_type(c, "Texture", dtor)` makes `struct Texture { handle: long }`. `fledge_handle(type, p)`
wraps a host pointer until `fledge_handle_free`; `fledge_handle_temp` until the outermost call returns. Either way
`dtor(p)` runs once. `fledge_handle_get(v, type)` gives `p`, or NULL for a freed or forged handle, so a script
cannot reach memory through a made-up number.

C functions. `fledge_extern(c, "fn set_pos(id: int, x: f64, z: f64)", set_pos)` lets Fledge call a C function
directly, with the types of `extern fn` (`fledge spec c`) and host structs by address: no fledge_values in between.
`python3 fledge_bind.py api.h` (in the release archive, or tools/ of a checkout) writes `fledge_bind_api(c)` with `fledge_type` and `fledge_extern` for each
struct and function of a C header, and lists what it leaves out.

Calls back. A host function may call `fledge_call`; the inner call has the same limits.

Coroutines. A script waits through a host function, without new syntax:

```c
static fledge_value wait(void *u, const fledge_value *a, int32_t n) { fledge_yield(a[0]); return fledge_none(); }
fledge_co *co = fledge_co_new(p, "patrol", args, 1, &err);   // fn patrol(id: int) { ... wait(30) ... }
int r = fledge_co_resume(co, fledge_none(), &out, &err);      // 2: waits, out is 30; 0: ended; 101: error
```

Each coroutine has a stack (the program's stack room and 256 KB) and memory of its own; `fledge_co_free` ends
one that waits, with a runtime error from its `fledge_yield`. Time limits do not apply to coroutines; the others do.
Each resume may come from another thread, also when the script waits inside nested calls, a `sort_by` or a
transaction of `sqlite`. Only one thread at a time may use a given coroutine handle.
Waiting while a loop or function around it holds Objective-C objects is a runtime error.

Machine code. `fledge_context_jit(c, 1)` compiles later programs with the Cranelift backend of `fledge run`
(`FLEDGE_EMBED_JIT=1` turns it on for new contexts). Calls then cost what a C call costs. Limits of memory and
time, `fledge_interrupt` and capabilities hold as in the interpreter (each round of a loop checks a flag, which costs
nothing measurable, so `fledge_interrupt` works without `fledge_set_interruptible`; a watchdog thread sets the flag
when the time is up). Limits of steps and the check of deep recursion need the interpreter, and
errors of capabilities have no line: use the interpreter for code you do not trust.
`fledge_free` frees the code as well. Free the coroutines of a program before, and do not use C function pointers, blocks
and Objective-C classes of the program after it. A program that started a server stays in memory, and the server goes on.

## Shaders at run time

EXPERIMENTAL. `fledge_shader` compiles Fledge source to shader code inside the game: what `fledge shader` does
(spec/shaders.md), without a process and without files. Materials that players edit, or graphs that turn into a shader
while the game runs, need it.

```c
fledge_shader_file files[] = {{"common", common_text}, {"lib/noise", noise_text}}; // use common, use lib/noise
fledge_shader_options o = {0};
o.target = "msl"; // spirv, hlsl, hlsl50, hlsl30, wgsl, glsl, webgl2, gles310
o.entry = "shade"; // NULL: all entry points
o.features = "hdr,shadows"; // what feature("hdr") finds
o.files = files;
o.file_count = 2;
size_t length;
char *error;
void *code = fledge_shader(source, &o, &length, &error);
if (!code) puts(error); // JSON as `fledge check` prints it, with the line in "at"
fledge_shader_free(code);
fledge_shader_free(error);
```

- The code is the same, byte for byte, as that of `fledge shader`. SPIR-V is 16 bytes aligned; text ends in a zero byte.
- `use` finds only the given files and the standard modules. The disk is not read.
- Any threads may call it at the same time, each with its own features. It takes a few milliseconds, on a thread that it
  starts with 64 MB of stack (only the pages in use cost memory). A graph editor can call it at each change.
- Source from players is safe to compile: wrong text gives an error. The shader it makes is as safe as any on the GPU,
  which means that an endless loop hangs the device.

`tools/shaderlib/build.sh OUT [TARGET]` builds `libfledge_shader.a`, which has only these two functions, for games that need
nothing else of Fledge: no JIT, no interpreter, no C code, no network. It needs only Rust, so it builds for
aarch64-apple-ios, aarch64-linux-android and wasm32-unknown-emscripten too. It adds 5.5 MB to a stripped Linux program
linked with `-Wl,--gc-sections`, 3.7 MB to a wasm32 one; libfledge.a adds 11.4 MB. Its only standard module is `math`.
`FLEDGE_SHADER_TARGETS="glsl"` before the command keeps only those of spirv, hlsl (with hlsl50 and hlsl30) and glsl (with
webgl2) that it names, besides msl and wgsl: a wasm32 program with `glsl` grows by 3.1 MB, 1.1 MB as gzip sends it.
Link one of the two libraries, not both. wasm32 has no threads and no unwinding: give the program 8 MB of stack
(`-sSTACK_SIZE=8388608` in Emscripten); there a bug in the compiler ends the program instead of giving an error.

## Compiled instead: a library with a header

libfledge compiles and runs source text inside the host. To link compiled Fledge into a C or C++ program
instead, mark functions `@export fn` and use `fledge build --release --lib static|shared` (spec/export.md).
The rule hosts get wrong there: a str, array or function value a call gives is freed when the call after the
next one starts. Copy it, or call `X_keep()`. Build with `fledge build --lib` (no `--release`) while testing:
that debug library stops a call that is given an expired result (FDG1031).

