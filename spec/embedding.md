# Embedding Fledge in C

libfledge runs Fledge code inside another program. The header is `include/fledge.h`.
`cargo build --release` makes `target/release/libfledge.a` (and a shared library next to it).
Link the static library with `-lm`; on Linux also with `-lpthread -ldl`.
`examples/embed/host.c` is a full example, and `bash examples/embed/build.sh` builds it.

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

Only functions that take and give these types can be called. A function without a result gives `FLEDGE_NONE`.
A text that Fledge gives stays valid until the next call on the same program. It always ends with a 0 byte.
All memory that a call makes is freed when it returns. Fledge has no global variables, so nothing is lost.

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

## Limits

Programs run in the interpreter (`fledge run --interpret`), unless the host asks for machine code (below).
One call runs at a time. Calls from other threads wait.
Calls use at most 1 MB of the caller's stack; `fledge_set_stack` changes that. Deeper recursion stops with FDG1009.
`exit` inside a call is a runtime error (FDG1016). `print` writes to standard output.
A runtime error leaks memory that the frames it skips over held: a few bytes for each.

## Game scripts (EXPERIMENTAL)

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
`python3 tools/fledge_bind.py api.h` writes `fledge_bind_api(c)` with `fledge_type` and `fledge_extern` for each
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

Machine code. `fledge_context_jit(c, 1)` compiles later programs with the Cranelift backend of `fledge run`
(`FLEDGE_EMBED_JIT=1` turns it on for new contexts). Calls then cost what a C call costs. Limits of memory and
time, `fledge_interrupt` and capabilities hold as in the interpreter (each round of a loop checks a flag; a watchdog
thread sets it when the time is up). Limits of steps and the check of deep recursion need the interpreter, and
errors of capabilities have no line: use the interpreter for code you do not trust.
