# Commands for quick work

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
Fields and types whose names begin with `_` are left out or refused. Names should be unique in a file.

- The snapshot equals: nothing happens. It differs: runtime error FDG1022 with `"diff"`, the changed lines:
  `["@@ 3","-\told line","+\tnew line"]` (`@@ N`: line N of the snapshot). The file stays as it was.
- It is missing: it is written, and `fledge test` reports `"snapshots":{"written":1,"updated":0}`. In CI mode
  (`fledge test --ci`, or the variable `CI` set to anything but empty, `0` or `false`) a missing one fails too.
- `fledge test --update` writes every snapshot that differs or is missing, also in CI.
- Programs take the mode from the variable `FLEDGE_SNAP`: `update` or `ci`; `fledge test` sets it for its flags.

The file is plain text to commit: a line `--- name`, the text, an empty line; a line of the text that starts with
`---` or `\` gets a `\` in front. Snapshots that no call uses any more stay; delete them by hand.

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
they are written in Fledge (`[1, 2]`, `{"a": 1}`, `P { x: 1 }`, `A(1, "q")`), texts inside them in quotes.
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
The Lua programs are those of the branch claude/bench-scripting.

## All commands

`fledge --help` lists them. Besides those above:

- `fledge check FILE`, `fix FILE`, `test FILE`: JSON on standard output; `fix` applies the fixes of the errors
  and warnings to all files of the program and repeats until nothing changes.
- `fledge build FILE [-o OUT]`: a native program from the JIT's code generator, quick to make.
  `--release`: optimised through C (clang or gcc); `--native` for this processor only; `--emit-c C` (or
  `FLEDGE_EMIT_C=C`) also keeps the generated C. Object files are cached (`FLEDGE_CACHE=DIR`, or `off`).
- `fledge shader FILE --target msl|wgsl|spirv|hlsl [-o OUT]`: see `fledge spec shaders`.
- `fledge outline [--all] FILE...`: headers without bodies; `fledge outline --calls NAME FILE`: uses, as JSON.
- `fledge spec [NAME]`, `fledge explain FDGxxxx`: the pages of the spec and of error codes.
- `fledge fix --migrate-float FILE...`: `float` meant f64 before 1.0; rewrites it to `f64` (spec/numbers.md).
- `--time` before FILE prints how long each step took, on standard error.

Exit codes: 0 success; 1 compile errors or failed tests; 2 wrong usage, or the command failed (FDG0000: missing
file, no `main`, no C compiler); 101 runtime error; a program's own `exit(code)`.

Environment: `FLEDGE_THREADS` (threads for parallel work, 1: none), `FLEDGE_NO_ASM=1` (no hand-written vector
code), `FLEDGE_CACHE`, `FLEDGE_EMIT_C`, `FLEDGE_NO_JAM=1` for `build --release` (no loop rounds side by side, below); `FLEDGE_TREE`, `FLEDGE_DUMP` for the interpreter (above).

## Nested loops in release builds

`build --release` runs several rounds of an outer loop side by side in one inner loop where that saves reading and
writing the same items again, or lets several sums grow at once. Results keep every bit: each item sees the same
operations in the same order. A loop qualifies when all of this holds:

- It is a `for` over numbers that holds one other `for` (which may hold a third), whose bounds do not depend on it.
- The bodies have only `let` and assignments of numbers: no `if`, `while`, `match`, `break`, `return`, `print`, `push`
  or other calls, except number built-ins and small functions that only compute a value. Contracts count as `if`.
- Indexes are sums of products of loop variables and of values that the loops do not change, such as `i*n+j`.
- The inner loop changes the same items in each outer round (`c[j] += x*b[k*n+j]`), or adds up a float that starts
  anew in each outer round (`s += a[i*n+k]*b[k*n+j]`). One total over both loops keeps its order and stays as it is.
- Int arithmetic may overflow only where its range follows from the bounds. A `+=` on `[int]` items does not qualify.

A test before the rounds checks that every index is in range, nothing overflows and the arrays do not overlap in a
way that matters; if it fails, and for the last rounds, the loop runs as written. So errors are the same too.

Few loops qualify. Of 224 programs of this repository it changes 4: three matrix products and the spectral norm. Of 13
common dense kernels written plainly (tests/jam.sh) it takes 3: a convolution that sums into one item, the covariance
and a transposed matrix times a vector. It leaves the Jacobi and Gauss-Seidel stencils, time steps of a stencil, a
convolution that spreads each item, an image convolution, Floyd-Warshall (with `if` and with `min`), LU, Cholesky and a
triangular solve as they are. Only `build --release` does this; `run` and plain `build` do not.
