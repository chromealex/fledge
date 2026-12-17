# Commands for quick work

## Scripts

`fledge FILE ARGS` is `fledge run FILE ARGS`. A file may start with the line `#!/usr/bin/env fledge`;
after `chmod +x` it runs as `./FILE ARGS`. The file need not end in `.fdg` then, but files it uses do.
Lines count from the first line of the file, that one too. `fix` and `outline` keep it.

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
