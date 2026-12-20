# Lint

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

`fledge lint FILE...` finds code that runs but is surely not what was meant. It also gives the FDG2xxx warnings of
`fledge check`. The codes below come only from `lint`: `check`, `run`, `test` and `build` do not look for them.
There are few rules, and each is made to give no false alarms: what cannot be decided from the code is not reported.

| Code | Finds | `--fix` |
|---|---|---|
| FDG2101 | unused variable | yes |
| FDG2102 | unused module | yes |
| FDG2103 | a var that never changes | yes |
| FDG2104 | result not used |  |
| FDG2105 | both sides the same |  |
| FDG2106 | condition always true or false |  |
| FDG2107 | condition tested twice |  |
| FDG2108 | loop without end |  |
| FDG2109 | function never called |  |
| FDG2111 | checked or unchecked without effect |  |

`fledge explain FDG2101` shows a wrong and a right example.

```
fledge lint main.fdg                 # {"ok":false,"file":"main.fdg","warnings":[...]}, as from `check`
fledge lint --fix main.fdg           # applies the fixes; "fixed" is their number
fledge lint --skip FDG2103,2109 a.fdg b.fdg  # several programs: {"ok":false,"checked":2,"programs":[...]}
```

FILE is a main file; the files it uses are looked at too, but not standard modules and packages. Exit code 0:
nothing found; 1: something found, or the program has errors; 2: wrong usage.

A fix keeps what the program does, and is only offered when the program still checks with it:

- An unused variable goes with its line when its value is a literal, a name or a list of them. When the value is a
  call of your function, the call stays: `let x = f()` becomes `f()`. Any other value (`a/b`, `xs[i]`, `pop(xs)`)
  could stop the program or change data, so there is no fix.
- A `use` line is not reported when the module, or one that it uses, has C code of its own (`link`) or a global
  whose start value calls a function.

Not reported: a name that is read anywhere in the same function, also in another block; `let _ = f()`; arrays, maps
and structs in a `var`; comparisons of an f64 or f32 with itself, the test for NaN; conditions in `assert`, between
constants and in generic functions; `while true`, and loops that call C code or a function that may call `exit`.

To keep a line as it is, end it with `// skip FDG2105`, or put that in a comment line above it.
