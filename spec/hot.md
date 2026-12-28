# Hot reload

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Hot reload puts changed functions into a program while it runs. Variables, data and open files stay.

```
fledge watch --hot game.fdg ARGS              # machine code (as `fledge run`)
fledge watch --hot --interpret game.fdg ARGS  # the interpreter
```

The program looks at its files every 100 ms (in projects of many thousand files or on slow disks less often, up to every
2 s) and compares what they say with the text it runs, so a change is taken whenever it was saved, also while the program
was still being compiled. It waits until the files have stayed the same for 50 ms, and up to a second for a file that is
suddenly empty or missing: some editors empty a file before they write it. Under `fledge watch --hot`, a change saved in
the last moment before the program ends by itself starts no new run; the next one does. On a change it checks the whole
program again, as `fledge check` does, and writes one JSON line to standard error:

| Line | What happened |
|---|---|
| `{"hot":"reloaded","changed":["step"],"added":["more"],"removed":[],"ms":0.8}` | the new code is in place |
| `{"hot":"rejected","file":..,"errors":[..]}` | the change has errors (as `check` gives them); the old code runs on |
| `{"hot":"full","reason":{..}}` | no room for more changes in this run (below); it goes on with the code it has until you start it again |
| `{"hot":"restart","reason":{"what":"struct","name":"S","why":".."}}` | the change cannot be made while it runs; the program stops with exit code 75 and `watch` starts it again |

`fledge watch --hot` starts the program again only for a restart, or when a file changes after the program ended.
Under `watch --hot` the exit codes 75 and 76 (errors, the program never started) are taken: end the program with others.

`fledge run --hot FILE` reloads the same way; where a restart is needed it ends with exit code 75.

## What can change

- The body of any function, also of functions in other files of the program, and constants (their uses change).
- New functions, structs and enums (new structs and enums after the old ones), new constants.
- A function that is removed stays as it was: code that runs may still call it.

A function takes its new code at its next call. Calls that run finish with the code they started with, and `main`
never starts again, so a change to `main` itself or to the loop that runs takes effect only after a restart.
Put the work of a long loop into functions. Function values made before the reload (`x => ..`, `let f = step`)
may keep calling the code they were made with.

## What restarts

- A struct or enum that changes its fields, variants or their types, or is removed; also when a struct becomes
  or stops being a value struct (spec/values.md), which another function's change can cause.
- A function whose parameter or result types change, and any change to `extern fn`, `link` or C files.
- A function that starts or stops storing into or growing data made before it was called (`push` into a
  parameter, storing a new text into a field of one). Running loops free the memory of each round by
  what they knew of the functions they call (spec/memory.md). So also one that starts to give older values a second place
  (`all[0] = all[1]`, `u.target = t`), or to give back older values. So does a change that gives a second name to an array
  which `x.items = filter(x.items, f)` puts back, or the first captured value to a type of function values in a struct.
  With machine code, any change of what the compiler
  knows of a function restarts too: whether it changes data, makes memory or may fail.

## Room

A run takes up to 4096 new functions and (machine code) 256 reloads. Places are not given back: also an inline function
used as a value, or a `parallel` or `spawn` body, takes a new one when its code changes. When the room is used up, the
program goes on with the code it has, and every change that does not fit logs `"hot":"full"`: stop it and start it again.

## Embedding

`fledge_reload(p, source, &error)` (include/fledge.h) does the same for a program of libfledge
(spec/embedding.md): 0 when the new code is in place, 1 with the errors when `source` has some, 2 when a new
program is needed, with `{"ok":false,"restart":{..}}` in `error`. On 1 and 2 the program stays as it was.
It may be called while a call runs, also from a host function; that call takes the new code at its next call of
each function. Up to 1024 new functions, counted as above, then 2. The new code keeps the limits, host functions
and capabilities that the program was compiled with: a `use` of a file or `link` without them is an error (1).

The embedded interpreter keeps the first and current descriptions of the program. A call or coroutine
can keep an intermediate one until it finishes. A reload can discard superseded function bodies when
no embedded calls are active, no waiting coroutines use its code and the program has no saved profile samples.
When the last function using a constant goes away, the interpreter releases its text, variant tag
or function value without captures. A function removed from the source keeps its slot, code and constants.
Adding new functions can still increase memory use. To start over, finish all calls and coroutines,
free the program and compile it again.

## Cost

Without `--hot` nothing changes. With `--hot`, the interpreter costs the same; machine code calls functions
through a table: fib(42) 1.5 s instead of 1.0 s, trees +9%, nbody the same. The command-line tools keep the old code in
memory. Each reload costs a check and a compile of the whole program (1 to 20 ms).
