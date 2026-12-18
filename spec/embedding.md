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

Only functions that take and give these types can be called (not f32). A function without a result gives `FLEDGE_NONE`.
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
A host function must not call `fledge_call`.

`fledge_reload(p, source, &err)` (EXPERIMENTAL) replaces the functions of a program, also during a call: spec/hot.md.
The new code keeps the limits, host functions and capabilities that the program was compiled with.

## How calls run

Programs run in the interpreter (`fledge run --interpret`), not as machine code.
One call runs at a time. Calls from other threads wait.
Calls use at most 1 MB of the caller's stack; `fledge_set_stack` changes that. Deeper recursion stops with FDG1009.
`exit` inside a call is a runtime error (FDG1016). `print` writes to standard output.
A runtime error frees all memory of the call, as a return does.

## Limits (EXPERIMENTAL)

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

## Contexts and capabilities (EXPERIMENTAL)

A context holds host functions and capabilities. Programs compiled in it get them; each has its own limits.
`NULL` is the default context, which `fledge_host` and `fledge_compile` use.

```c
fledge_context *cx = fledge_context_new();
fledge_context_host(cx, "fn setting(key: str) -> str", setting, NULL);
fledge_allow(cx, "fs");                       // gives 1 for an unknown name
fledge_program *p = fledge_context_compile(cx, source, &err);
fledge_context_free(cx);                      // p keeps working
```

A program can do nothing outside its memory unless the host grants it.
Calling something that needs a capability that is missing stops the call with FDG1027.

| capability | what needs it |
|---|---|
| `fs` | `read_file`, `write_file`, `file_exists`, modules `fs` and `sqlite`, loading and saving files in `image`, `audio`, `csv`, `zip`, `log`; `use` of a file of the program (refused at compile time) |
| `net` | modules `http`, `websocket`, `mail`, `postgres`, requests of `llm` |
| `process` | `read_input`, `args`, modules `process`, `terminal`, `window`, `jobs`, sound devices, `time.sleep` |
| `env` | environment variables (`process.env`, keys of `llm`) |
| `ffi` | `extern fn` of the program, `use c`, `link` (refused at compile time) |

`"all"` grants every one. Other modules only compute and need none.
`spawn` and `parallel` do not run in embedded programs (FDG1027).
