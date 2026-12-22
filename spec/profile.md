# Profiling

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`fledge profile FILE [ARGS]` runs a program as `fledge run` does and tells where its processor time went. The output
of the program stays as it is; the result is the last line of standard error:

```json
{"profile":{"seconds":1.204,"cpu_seconds":1.198,"samples":1142,"outside":0.3,
"functions":[{"name":"count","file":"main.fdg","at":"12","self":71.2,"total":80.4}],
"lines":[{"file":"main.fdg","at":"15","self":44.0,"source":"n += words[w]"}]}}
```

`self` is the time in a function without the functions it calls, `total` with them, both in percent of
`cpu_seconds`. At most 20 functions and 10 lines, the largest first. `outside` is time without any Fledge function
below it, such as the runtime's own threads that sort a large array.

```sh
fledge profile main.fdg big.txt                 # big.txt goes to the program
fledge profile --text main.fdg                  # a table instead of the JSON
fledge profile -o out.json main.fdg             # for https://speedscope.app
fledge profile -o out.folded main.fdg           # folded stacks, for flame graphs
fledge profile -o out.trace.json main.fdg       # for chrome://tracing and https://ui.perfetto.dev
fledge profile --seconds 5 server.fdg           # stops the program after 5 seconds
```

Options stand before FILE; `-o` may be given twice. `--allow` and `--feature` work as in `fledge run`. Ctrl-C ends
the program and still gives the result, as do `exit(1)` and a runtime error. A stack overflow does not.

Folded stacks are one line for each stack, outermost function first, with its nanoseconds: `main;work;count 85123000`.
The speedscope file and the trace are not a timeline: each stack is shown once, as long as all its samples together,
and the trace merges the stacks into one tree of calls, as a flame graph does.

## What is measured

Up to 1000 times a second, a thread of its own looks at each thread of the program that has used processor time and
notes its stack. Nothing is added to the code of the program: `fledge run`, `build` and the interpreter have no
part of the profiler in them, and a program under `fledge profile` runs a few percent slower.

- Only processor time: waiting for the network, a file, `time.sleep` or a lock does not show.
- All threads count, so `cpu_seconds` can be more than `seconds`. A thread that lives less than a millisecond may
  be missed.
- Runtime and C functions have no entry of their own. Their time belongs to the Fledge function and line that calls them
  (allocation, `sort`, text functions, `extern fn`).
- A function put in place of its call is still shown when its line is known.
- The numbers are samples: they differ a little from run to run, and a share below 1 % says little.
- A stack of more than 1024 calls keeps the innermost ones below `(deeper stack)`.
- On Linux with x86-64 the caller of a C function is found by looking through the stack; rarely it is the wrong one.

It measures the machine code of `fledge run`. For a `--release` build use the system's profiler (Instruments, `perf`)
on a program built with `-g`. It works on macOS, Linux and Windows with x86-64 or arm64.

## Embedded programs

```c
fledge_set_profiling(p, 1);                       // from now on, starting with an empty profile
/* calls */
fledge_set_profiling(p, 0);                       // what was measured stays
size_t n = fledge_profile_folded(p, NULL, 0);     // bytes with the final 0; 0 when there is nothing
char *text = malloc(n);
fledge_profile_folded(p, text, n);                // or fledge_profile_speedscope
```

Each call of `fledge_call` adds to the profile, for programs in the interpreter; `fledge_set_profiling` gives 1 for a
program that runs as machine code (`fledge_context_jit`) or a system where it does not work. Coroutines are not
measured. With profiling off, a call from the host reads one flag and Fledge code does nothing. On Linux it uses the
signal SIGPROF and passes signals that it did not ask for on to the handler the host had.
