# Debugging

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

## Stack traces

`--trace` makes a runtime error list the calls that led to it, innermost first, each with its function, file
(only when it is not the main file) and line: the line of the error in the first, of the call in the others.

```
fledge run --trace prog.fdg        // also run --interpret, test, build and build --release
{"ok":false,"runtime_error":{"code":"FDG1001","message":"index 5 is out of range for length 3","file":"deep.fdg","line":3,
 "trace":[{"function":"pick","file":"deep.fdg","line":3},{"function":"middle","line":5},{"function":"main","line":10}]}}
```

Without `--trace` compiled code keeps no calls and runs at full speed; with it each call costs a few
instructions more. Debug builds (`-g`) keep them always. At most 1024 calls deep are kept.

A bad memory access is FDG1033, with the address and, where calls are kept, the function that ran. It comes from C code that the program calls (`extern fn`); in a program without any it is a bug in Fledge.
It ends the process at once with exit code 101, also in handlers, jobs and tasks, as no memory can be trusted any more;
nothing is cleaned up (on Windows, output that was not written yet is lost). `fledge test` prints its report up to that
test, with `"not_run"`, the number of tests after it. A full stack is another error, FDG1009.

## Debug builds

`fledge build -g FILE` builds through C without optimisation, for lldb and gdb:

- lines are those of the .fdg files (`#line`), also of other files of the program and of standard modules
  (copied to the cache folder of fledge), so breakpoints, stepping and the call stack work on Fledge source;
- variables, parameters and fields have their Fledge names (one that C reserves gets a `_`: `int_`);
  temporaries of the generated C are hidden; functions are `f_NAME`;
- types say what is inside: `A_i` is an `[int]`, `M_zi` a `{str: int}`, `En3` an enum or `T?`, `tn_bool` a bool;
  a `T?` of a str, array, map or struct has the type of the T, and `none` is a null pointer, which lldb prints as NULL.

`fledge build --release -g FILE` is optimised as `--release`, with the same information: lines can jump
and some variables show as optimised out. `--emit-c C` keeps the C of either. On macOS the debug information
goes to `OUT.dSYM` next to the binary.

## lldb

```
fledge build -g prog.fdg
lldb prog
(lldb) command script import editors/lldb/fledge.py
(lldb) b prog.fdg:12
(lldb) run
(lldb) frame variable
(int32_t) count = 42
(tn_str *) greeting = 0x... "hello"
(A_i *) nums = 0x... len=3 { [0] = 1 [1] = 2 [2] = 3 }
(M_zi *) ages = 0x... len=2 { ["ann"] = 31 ["bob"] = 42 }
(En2 *) found = 0x... some(1)
```

editors/lldb/fledge.py (from the repository: https://github.com/chromealex/fledge/tree/main/editors/lldb) shows a str as its text, arrays and maps by their items, enums and `T?` as their variant
with its values, bools as true and false. gdb works too (lines, names, stepping), without these formatters.

## Editors: fledge dap

`fledge dap` is a Debug Adapter Protocol server over standard input and output, in front of lldb-dap (in
Xcode on macOS; LLVM's lldb-dap elsewhere; or the path in `FLEDGE_LLDB_DAP`). A `launch` whose `program` is a
.fdg file builds it with `fledge build -g` first (`"release": true`: `--release -g`); a compile error fails
the launch with its message. The formatters are loaded by themselves. The rest is lldb-dap's: breakpoints,
step in, over and out, the call stack, variables, watch and evaluate (C expressions over the Fledge names).

The VS Code extension (editors/vscode, spec/editors.md) registers the debugger `fledge`: F5 on a .fdg file
debugs it; a launch.json entry is

```json
{ "type": "fledge", "request": "launch", "name": "Debug", "program": "${file}", "args": [], "cwd": "${workspaceFolder}" }
```

Not yet: code of `fledge run` (the JIT) is not visible to debuggers; debug a `build -g` binary instead.
