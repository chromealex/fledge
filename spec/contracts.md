# Contracts

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

A function can say what it needs and what it promises. `run`, `test`, `build` and `--interpret` check every
clause; `build --release` checks only `requires`, or all with `--contracts=all`. `--no-contracts` checks none,
in any of them. A false clause stops the program, or fails the current test, with FDG1028 and a message that
names the clause and the values in it.

```
fn isqrt(n: int) -> int requires n >= 0 ensures result*result <= n && (result+1)*(result+1) > n {
	var r = 0
	while (r+1)*(r+1) <= n {
		r += 1
	}
	return r
}

fn add(xs: [int], x: int)
	requires x > 0
	ensures len(xs) == old(len(xs)) + 1 {
	push(xs, x)
}

struct Range {
	lo: int
	hi: int
	invariant lo <= hi
}
```

`print(isqrt(int(args()[0])))` on line 9, run with the argument -4, stops with
`{"code":"FDG1028","message":"requires n >= 0 of isqrt failed: n = -4","line":9,"clause_line":1}`.

- `requires COND` and `ensures COND` come after the signature, before `{`, on the same line or on lines of
  their own, any number of each. COND is a bool expression of the parameters.
- `requires` is checked when the function is called: a false one is a mistake of the caller.
  `ensures` is checked when it returns: a false one is a mistake of the function.
- In `ensures`, `result` is the value the function gives, and `old(x)` the value of `x` at the call.
  `old` copies numbers and str; an array or struct is shared, so write `old(len(xs))`, not `old(xs)`.
- For `-> T?` and `-> T!`, `result` is the T, and `ensures` is checked only when there is one; a none or an
  error goes back unchecked. `-> !` and functions without a result have no `result`.
- `invariant COND` among the fields of a struct names the fields directly. It is checked when a struct
  literal is made and after each store to a field. A later repair is too late. This includes local and
  global variables, aliases, parameters, loop items, value structs and structs of another file.
  A function that assigns through a struct parameter also checks it on return.
- A store checks the structs on its path from the inside out. For `o.r.lo = 9` that means `r`, then `o`.
  For `rs[next()].lo += 1` it means the selected item. The index is evaluated once, before the right side.
  A built-in such as `push(o.items, x)` as a statement or `let x = pop(o.items)` checks `o` too.
- A local `let` keeps the enclosing structs of a shared field or item. After `let items = o.items`,
  `push(items, x)` checks the same `o` even if the variable now names a different object.
  The same applies to a chain of such names and to items of a `for` loop. A value struct is a copy.
- Limits: no invariants on generic structs. No checks on writes by C or on a built-in mutation inside a
  larger expression. There are no back pointers. An alias passed through a call, a mutable variable or
  another container need not retain checks of its enclosing structs.
- `json.read` and `config.read` give a value that breaks the invariant as their error (`T!`), with the
  message of FDG1028 (not in release builds without `--contracts=all`).
- The `"line"` of a false `requires` is the line of the call, `"clause_line"` that of the clause (with
  `"clause_file"` in another file). It is the clause's own line when the call is not known: a call through a
  function value, or of a function whose parameters are all structs or enums. For `ensures` and an invariant,
  `"line"` is the clause.
- The message shows the names in the clause, the sides of its comparisons and, for `ensures`, the
  arguments: numbers, bool, str and enums without values as they are, arrays and maps by their length.
- Clauses may not change anything; they may run twice when they fail. Not on shader functions.
- Recursion checks every call. `fledge outline` shows the clauses as part of the header.

## Open visibility and invariants

Names beginning with an underscore have no special access restrictions. Types, functions,
constants and fields are accessible to every file that may use theirs: all files, but for code under
`internal/` (`fledge spec packages`). Existing invariants
are optional correctness contracts, not access control or a security boundary.

Invariants are checked only in the cases described above, and release builds check them only with
`--contracts=all`. Do not rely on invariants as a sandbox; capabilities
remain independent.

## Checked when the program is compiled

`check`, `run`, `build` and the language server report a clause that fails in every run as FDG0024 at the call or store. For example,
`print(isqrt(-4))` in `main` gives `requires n >= 0 of isqrt always fails here: n = -4`.

This is a check for simple cases, not verification. The compiler follows `main` and the functions it calls with
what is known without running: constants and ranges of numbers, str literals, the lengths of arrays and the fields
of structs made on the way. It stops at the first place that a run may not reach, and it reports only what is
certain. So no message does not mean that the contracts hold: they are still checked at run time.

- Not reported: a call in a branch that may not be taken, or after a `return` or `exit` that may happen; after a
  loop whose end is not known, the start of a thread, or a call of a function value or of C code of the program.
- A file without `main` has no place that is certainly reached, so `fledge check` of it reports no FDG0024.
- `fledge test` does not report it: a test may break a contract on purpose, and fails with FDG1028.
- With `--no-contracts` nothing is reported; `build --release` looks only at the clauses it checks.
- The work is bounded: a large program costs no more than a small one, and is followed less far.

## Cost

The compiler inserts `requires` at entry, `ensures` and invariants of changed parameters before each
`return`, and calls to invariant checks at construction and after stores. A call of a function with
`requires` also stores its line. The table predates checks after stores. Programs in
bench/contracts, best of 9 runs, Apple M3 Ultra, load ~35, 2026-12-18 (seconds):

| program | what is checked | release | `--contracts=all` | `--no-contracts` | run (JIT) | run `--no-contracts` |
|---|---|---|---|---|---|---|
| step | requires and ensures of a 3-instruction function, called for every Collatz step | 0.38 | 0.59 | 0.38 | 0.97 | 0.83 |
| trees | requires, ensures, invariant on every node, recursive | 0.033 | 0.035 | 0.030 | 0.093 | 0.076 |
| sort | invariant on 1M struct literals, requires and ensures once | 0.061 | 0.056 | 0.059 | 0.092 | 0.092 |

A clause as costly as the work of its function (step) is paid in full. `requires` guards against callers, the
one mistake a tested function cannot rule out, and costs little; `ensures` and invariants find mistakes of
the function itself, which tests find too. So release builds keep `requires` only.

## Habits from other languages

`fledge fix` rewrites: Eiffel's `require` and `ensure` to `requires` and `ensures`, and `Result` in a clause to
`result`; D's `in (x > 0)` and `out (r; r > 0)`, C++26's `pre(x > 0)` and `post(r: r > 0)`, Ada's
`with Pre => x > 0, Post => ...` to `requires` and `ensures`; Python's `assert x > 0, "message"` keeps the message
as a comment; Kotlin's `require(x > 0)` and Swift's `precondition(x > 0)` at the start of a body move into the
signature as `requires x > 0`.
