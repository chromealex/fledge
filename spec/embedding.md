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

## Capabilities (EXPERIMENTAL)

An embedded program may not touch files, the network, the environment or other programs: a `use` of what needs
that is FDG0018 when it compiles. `fledge_allow("read:./data,net:api.example.com", &err)` grants capabilities to
the programs compiled after it; `"all"` lifts every limit, `"none"` is the start. The program's own `allow` lines
grant nothing. Paths and hosts outside the grant stop the call with FDG1027. Names: spec/permissions.md.

## Limits

Programs run in the interpreter (`fledge run --interpret`), not as machine code.
One call runs at a time. Calls from other threads wait.
Calls use at most 1 MB of the caller's stack; `fledge_set_stack` changes that. Deeper recursion stops with FDG1009.
`exit` inside a call is a runtime error (FDG1016). `print` writes to standard output.
A runtime error leaks memory that the frames it skips over held: a few bytes for each.

## Compiled instead: a library with a header

libfledge compiles and runs source text inside the host. To link compiled Fledge into a C or C++ program
instead, mark functions `@export fn` and use `fledge build --release --lib static|shared` (spec/export.md).
The rule hosts get wrong there: a str, array or function value a call gives is freed when the call after the
next one starts. Copy it, or call `X_keep()`. Build with `fledge build --lib` (no `--release`) while testing:
that debug library stops a call that is given an expired result (FDG1031).
