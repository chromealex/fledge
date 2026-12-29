# Commands for quick work

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

## Scripts

`fledge FILE ARGS` is `fledge run FILE ARGS`. A file may start with the line `#!/usr/bin/env fledge`;
after `chmod +x` it runs as `./FILE ARGS`. The file need not end in `.fdg` then, but files it uses do.
Lines count from the first line of the file, that one too. `fix` and `outline` keep it.

## JSON of errors and tests

Each error of `check` has `code`, `message`, `at`, `source` (the text of its line) and, where one is obvious,
a `fix` with its own `at` and `replace_with`. `at` is the place: `"240:8-30"` is line 240, columns 8 to 30
(the end column is the first one after the place), `"240:8-241:3"` a place over lines, `"240:8"` an empty place,
where a fix inserts text. Lines and columns count from 1, a tab is one column. Runtime errors (of `run`, `build`
and `test`) know only the line: `"at":"240"`. `file` is there only when it is not the main file.
An error without a fix that repeats one before it is not shown again; its line goes into `more_lines` of the first.
`fledge test` lists only the failing tests; `fledge test --all` lists the passing ones too.
Rust code reads `at` with `fledge::diag::parse_at`.
A test that draws values with `prop` (EXPERIMENTAL, `fledge spec prop`) runs 100 times; when it fails, its entry
also has `"seed"`, `"case"` (which run failed), `"shrinks"` and `"input"` (the shrunk values as Fledge writes
them). `fledge test --seed N` repeats those runs, `--cases N` changes 100; with `--all` a passing one shows `"cases"`.

## Snapshot tests (experimental)

`snap(name, x)` compares the text of x with the snapshot `name` in `__snapshots__/FILE.snap`, next to the source
file FILE.fdg of the call. It works in tests, `run`, the interpreter and built programs (they keep the path).
A str is stored as it is; other values as Fledge writes them (`[1, 2]`, `Item { name: "tea", price: 1.5 }`,
`Circle(1.0)`, `none`, `ok(1)`, json.Value as JSON), on one line, or one item per line, a tab deeper, where a line
would pass 80 columns. Map keys of numbers and str are sorted; floats are the shortest text that reads back exactly.
Names should be unique in a file.

- The snapshot equals: nothing happens. It differs: runtime error FDG1022 with `"diff"`, the changed lines:
  `["@@ 3","-\told line","+\tnew line"]` (`@@ N`: line N of the snapshot). The file stays as it was.
- It is missing: it is written, and `fledge test` reports `"snapshots":{"written":1,"updated":0}`. In CI mode
  (`fledge test --ci`, or the variable `CI` set to anything but empty, `0` or `false`) a missing one fails too.
- `fledge test --update` writes every snapshot that differs or is missing, also in CI.
- In a program with `allow` lines, writing a snapshot needs `write` (`fledge spec permissions`).
- Programs take the mode from the variable `FLEDGE_SNAP`: `update` or `ci`; `fledge test` sets it for its flags.

The file is plain text to commit: a line `--- name`, the text, an empty line; a line of the text that starts with
`---` or `\` gets a `\` in front. Snapshots that no call uses any more stay; delete them by hand.

## Choosing tests

`fledge test --filter TEXT FILE` runs the tests with TEXT in their name; `--in shapes.fdg` those of the file
shapes.fdg (in any folder; `lib/shapes.fdg` names it more exactly). Both may be given several times: a test must fit one
TEXT and one file. Other tests are not compiled, and counted: `{"ok":true,"passed":2,"failed":0,"skipped":40}`.
When none fits, or the program has no test at all, nothing was tested: the command fails (FDG0031, exit code 2).
`fledge test --list FILE` runs nothing and prints `{"ok":true,"tests":[{"name":"adds","at":"12"},...]}`, with
`file` for tests that are not in the main file. It follows `--filter` and `--in` too.

## Coverage (experimental)

`fledge test --coverage FILE` also says which lines ran:

```json
"coverage":{"lines":22,"hit":17,"files":[{"file":"main.fdg","lines":14,"hit":12,"missed":["16","40-42"],"partly":["20"]}]}
```

`lines` are lines on which a statement or a value of a `match` begins. `missed` ran never; `partly` ran, but
not all that is on them (`if x { return 1 }` when x was never true). `--coverage=text` prints a table instead of the JSON;
`--lcov OUT` writes the file OUT in the LCOV format (`DA` lines and `FN` functions), for editors, genhtml and CI
services. It works with `--interpret`, `--filter` and property tests, and also when tests fail: what ran until then counts.

- Counts are exact with `parallel`, `spawn` and generic functions (all instances together); a `parallel for` counts once
  where it stands, its body once per round.
- Not counted: tests themselves, standard modules, shaders (they run on the GPU), C code (`extern fn`, `link`), start
  values of globals, an inline function `x => ...` apart from its line, and what an `if` on `target.os` or `feature()`
  leaves out. A function that nothing calls counts as missed.
- Programs run slower with it, as each statement counts; without it nothing changes.

## init

`fledge init [DIR]` starts a program in this folder, or in DIR, which it makes if needed: `fledge.toml`, `main.fdg`
with a function, a test and `main`, `.gitignore`, and `AGENTS.md` with short rules for coding agents. It never changes a file: when `fledge.toml` or `main.fdg` is there,
it writes nothing and fails; a `.gitignore` or `AGENTS.md` that is there stays (`"kept"`).

## doctor

`fledge doctor` looks at what Fledge can use here, and changes, writes and downloads nothing:
`{"ok":true,"checks":[{"name":"c-compiler","status":"ok","found":"/usr/bin/cc (...)"},...]}`. `status` is `ok`; `missing`:
something does not work, and `fix` says what to do (then `"ok":false`, exit code 1); `old`: found, but a GCC before 11 or a
clang before 14 on Linux, which Fledge does not support (`found` and `fix`); or `optional`: needed only for what `fix` names. It looks at the compiler and PATH, the C compilers, the macOS SDK and Metal compiler, wasi-sdk, lldb-dap, git,
the cache, and the fledge.toml and fledge.lock of this folder. The home folder is shown as `~`, of `FLEDGE_*` variables only
the names, and credentials in URLs as `***`. `--text` prints lines for people.

## Shell completion

`fledge completion bash|zsh|fish|powershell` prints a script made from `fledge --help`:

```sh
source <(fledge completion bash)      # in ~/.bashrc; zsh: the same with zsh, in ~/.zshrc after compinit
fledge completion fish | source       # in ~/.config/fish/config.fish
fledge completion powershell | Out-String | Invoke-Expression   # in $PROFILE
```

## lint

`fledge lint FILE...`: spec/lint.md.

## explain

`fledge explain FDG0005` (or `0005`, `5`, several codes) prints the entry of a code, written for an agent: what it
means, a wrong example that gives the code, the fixed one, and `fledge fix: yes` when `fledge fix` repairs that
example. With no code it reads standard input and explains every code in it: `fledge check f.fdg | fledge explain`.
The entries are the sections of spec/codes.md (`fledge spec codes`), at most 120 tokens each; tests/explain.sh
compiles and runs every example.

## fmt

`fledge fmt FILE...` indents each line with one tab per open block or bracket level (brackets opened on one
line count once, a line after an operator gets one more), removes blanks at line ends and empty lines at the
end, and ends the file with one newline. It removes the blanks around binary operators: `+ - * / % == != < > <= >=
&& || ?? & | ^ << >> ..` where a value comes before them (`x = a+b*(c-1)`, `if i<n&&ok {`, but `return -1`); blanks
stay around `=`, `+=` and the other assignments, `=>`, `->`, after `,` and where two signs would read as one
(`a- -b`). On all .fdg files of the repository this saves 4.3% of the tokens (o200k_base, without comments);
no blanks around `=` would save about 1.3% more, but `x=a+b` hides where the assignment is. Nothing else changes:
lines are not joined or split, and the text of strings and comments, also of @"..." strings over several lines,
stays as it is. A file whose first line ends with \r\n gets \r\n at every line end; any other file gets \n.
Running it twice changes nothing.
`fledge fmt --check FILE...` changes no file; it prints `{"ok":false,"unformatted":[...]}` and exits with 1
if some file would change. Tabs are blanks everywhere, and error columns count a tab as one character.
`.editorconfig` sets tabs for editors.

## eval

`fledge eval CODE [ARGS]` runs CODE and prints the value of its last statement, if it has one.
CODE may hold `use` lines, items (`fn`, `struct`, `enum`, `const`) and statements, in any order;
statements go into `main` in their order. A text prints as it is; arrays, maps, structs and variants print as
they are written in Fledge (`[1, 2]`, `{"a": 1}`, `P { x: 1 }`, `A(1, "q")`), texts inside them in quotes
and with the escapes of a literal (`["a\"b"]`).
Errors are JSON as in `check` and `run`, with lines and columns of CODE. Exit codes are those of `run`.

```
fledge eval 'sum(map(range(0, 10), x => x * x))'     # 285
fledge eval 'split("a,b", ",")'                      # ["a", "b"]
```

## repl

`fledge repl` reads code from standard input. Each input is taken once it is complete: all brackets closed,
and the last line does not end with an operator or comma. It works as in `eval`, and keeps what worked:
`use` lines, items (a new `fn f` replaces the old one) and statements, so variables stay. An input with an
error, also a runtime error, is forgotten. Errors count lines from the start of their input.

To keep variables, the repl runs the whole program again for each input, in a new process, and leaves out the
output that came before. So statements with effects outside the program (files) run again. Each input costs
about 2 ms. On a terminal it shows `> `, and `. ` while an input goes on.

## watch

`fledge watch FILE [run|test|check] [ARGS]` runs the command (default `run`) and again whenever the main file
or a file it uses changes; a run that has not ended is stopped first. It looks at the files every 100 ms.
After each run it writes `{"watch":"run","exit":0,"files":2}` to standard error. Stop it with Ctrl-C.
`fledge watch --hot FILE [ARGS]` (EXPERIMENTAL) instead puts changed functions into the program while it runs,
keeping its data: spec/hot.md.

## The interpreter

`fledge run --interpret file.fdg a b` runs the program without making machine code.
`fledge test --interpret`, `fledge eval --interpret`, `fledge repl --interpret` and `fledge watch --interpret`
do the same; `--interpret` comes right after the command word.
It uses the same checker and runtime, so output, errors and exit codes are the same as `fledge run`.
tests/run.sh runs every program in tests/ok both ways and compares them.
`tools/fuzz.py --interpret` compares both on random programs.
On macOS and Linux `fledge` starts `fledge-interp` for it, from its own folder or `../libexec`: the interpreter without the
compilers, to take less memory. Without that file `fledge` interprets by itself.
Of the standard modules it reads only the functions that the program can call.
Use it where machine code cannot be made, or to embed Fledge (spec/embedding.md).

Each function becomes bytecode: typed instructions on registers, as Fledge knows every type.
A loop in C (src/vm.c) runs it; calls between functions stay in that loop.
Common pairs are one instruction, such as compare and jump, or `a * b + c`.
What is rare (`match`, maps, most built-ins) runs as Rust closures on the same registers (src/interp.rs).
A function with `?` inside an expression runs as closures as a whole.
`FLEDGE_TREE=1` runs everything as closures, as before the bytecode; `FLEDGE_DUMP=1` prints the bytecode.

Loops run 5 to 20 times slower than machine code.
`bench/interp.py --lua DIR` compares it with the closures it used before, Lua and the interpreter of LuaJIT:

<!-- chart: interp unit=" s" title="Interpreters" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, median of 3" -->
![Interpreters](../bench/charts/interp.svg)

| | tree (before) | bytecode | Lua 5.5.1 | LuaJIT -joff |
|---|---:|---:|---:|---:|
| fib | 13.2 | 🟢 **4.79** | 🔴 13.9 | 5.71 |
| sieve | 1.07 | 🟢 **0.649** | 1.5 | 🔴 1.81 |
| matmul | 4.87 | 🟢 **3.75** | 🔴 19.1 | 7.23 |
| nbody | 4.42 | 🟢 **1.93** | 🔴 11.5 | 4.71 |
| collatz | 11.8 | 🟢 **4.41** | 24.2 | 🔴 26.7 |
| words | 0.668 | 🟢 **0.418** | 🔴 1.71 | 1.6 |
| trees | 0.554 | 🟢 **0.226** | 🔴 2.34 | 0.819 |
| sort | 0.158 | 🟢 **0.143** | 🔴 5.82 | 4.2 |
| text | 🟢 **0.25** | 0.261 | 🔴 2.95 | 2.81 |
| pipeline | 🟢 **0.635** | 🟢 **0.631** | 🔴 2.19 | 1.54 |

🟢 best in row, 🔴 worst in row. Times include checking. Lua 5.4 was not installed; Lua 5.5.1 was.

## All commands

`fledge --help` lists them. Besides those above:

- `fledge check FILE`, `fix FILE`, `test FILE`: JSON on standard output; `fix` applies the fixes of the errors
  and warnings to all files of the program and repeats until nothing changes.
- `fledge build FILE [-o OUT]`: a native program from the JIT's code generator, quick to make.
  `--release`: optimised through C (clang or gcc); `--native` for this processor only; `--wide`: on x86-64,
  functions with loops over arrays also get code for AVX2, which runs where the processor has it, with the same results
  (`FLEDGE_NO_ASM=1` turns it off; a larger program, and no gain where loops are short); `--emit-c C` (or
  `FLEDGE_EMIT_C=C`) also keeps the generated C, which gives the same last bits of floats without further flags (clang, gcc); with MinGW gcc, add `-Wa,-muse-unaligned-vector-move`. Object files are cached (`FLEDGE_CACHE=DIR`, or `off`).
- `fledge shader FILE --target msl|wgsl|spirv|hlsl|hlsl50|hlsl30|glsl [-o OUT]`: see `fledge spec shaders`.
- `fledge outline [--all] FILE...`: headers without bodies; `fledge outline --calls NAME FILE`: uses, as JSON.
- `fledge context`, `query`, `api`, `impact`, `verify`, `mcp`, `fix --preview`, `spec --json`: `fledge spec agents`.
- `fledge test --only FILE:LINE,... FILE`: only the tests that start on these lines; the others count as `skipped`.
- `fledge spec [NAME]`, `fledge explain FDGxxxx`: the pages of the spec and of error codes.
- `fledge fix --migrate-float FILE...`: `float` meant f64 before 1.0; rewrites it to `f64` (spec/numbers.md).
- `--time` before FILE prints how long each step took, on standard error.

Exit codes: 0 success; 1 compile errors or failed tests; 2 wrong usage, or the command failed (FDG0000: missing
file, no `main`, no C compiler; FDG0031: no test); 101 runtime error; a program's own `exit(code)`.

If standard output fails, for example on a full disk, the program keeps running. At the end it reports the error
on standard error and changes an exit code of 0 to 1. Other exit codes stay the same.
If the reader closes a pipe early (`./x | head`), a built program on Unix normally ends with SIGPIPE (141).
With `fledge run` or on Windows it continues and drops the remaining output.
A library (`--lib`) leaves error handling to its host, which can check `ferror(stdout)`.
A C signal handler without `SA_RESTART` can interrupt a write and cause an output error.

macOS versions: `fledge` itself needs macOS 11.0 or later (tested on 15; 11 to 14 are supported by design but untested).
A program from `build`, with or without `--release`, on Apple silicon or Intel, needs the macOS major version it was
built on: built on macOS 15.6 it needs 15.0. To give it to people with an older one, set the version when you build:
`MACOSX_DEPLOYMENT_TARGET=11.0 fledge build --release FILE`. Libraries of `link` lines may need a newer one.

Environment: `FLEDGE_THREADS` (threads for parallel work, 1: none), `FLEDGE_NO_ASM=1` (no hand-written vector
code), `FLEDGE_CACHE`, `FLEDGE_EMIT_C`; `FLEDGE_TREE`, `FLEDGE_DUMP` for the interpreter (above).
