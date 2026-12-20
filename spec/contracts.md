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
- A mutable alias of a field keeps the checks of the object it currently selects. Reassigning it to a
  fresh array clears those checks. An earlier `let` still checks the object it selected.
- A direct call such as `change(o.r)` or `change(row.items[i])` can carry the parent checks into the
  called function. A store there checks the parent before the next statement. A chain of direct
  calls keeps these checks, including recursion forwarding the same kinds of owners in the same
  parameter positions. Repeated calls use the objects of each call. A local `let f = change`
  or another immutable name for it keeps these checks in `f(o.r)`. A local function variable can also
  select a named function by assignment or a `match` arm. A call of that variable as a statement,
  a local initializer, an assignment to a local or a return value uses the selected function's checks.
  Copying the variable keeps its current selection, also in a loop. A nested `pop` or
  `remove` of such a field checks its parent where the expression runs, including in a short-circuit test.
- Local literals such as `let refs = [a.r, b.r]` or `let refs = { "a": a.r, "b": b.r }` keep
  the corresponding parent for each item through subscripts and `len`. Standalone `push`, `insert`,
  `pop`, `remove` and `reverse` statements keep the checks with the corresponding items.
  A standalone `sort_by(refs, x => x.age)` with a one-argument key also keeps the checks
  in step with the items. Keys run once per item in input order. Items with equal keys keep
  their relative order and their own checks. An inline comparator such as
  `sort_by(refs, (a, b) => a.age<b.age)` also moves each item with its checks.
  The comparator runs on the original items, once for each requested pair.
  A `let` or `var` initialized directly by `pop(refs)` or `remove(refs, i)` keeps the checks of
  the extracted item, even after another item takes its place. This also works for the first
  operation in expressions such as `change(pop(refs), n)`, `let x = remove(refs, i).x`
  or `saved = pop(refs)` where saved is a local. The same applies
  to a direct call such as `set_first(refs)` when the function uses the parameter only in
  these ways or passes it on to another such function. Indexed replacements in the function
  also update the caller's checks. The items in the literal must be names or direct fields of names. The keys must
  be names or literals. Assigning `refs[i] = other.r` replaces its checks, including on a new
  map key. An alias saved before replacement still checks the original parent. The index of
  `refs[next()].x = n` runs once and the check uses the selected parent even when the right side
  removes the item or replaces it. The same holds for the first argument of a direct call such as
  `change(refs[next()], f(refs))` used as a statement or a local initializer.
- Limits: no invariants on generic structs or checks on writes by C. There are no back pointers.
  Checks of enclosing structs can be lost when a container escapes, is passed to a function
  outside the cases above, is sorted with a two-argument function passed directly by name or is resized in other nested expressions.
  They can also be lost through other function values (including a closure that captures data), a function with
  inline or parallel code, a complex receiver, or a recursive call that
  adds new enclosing structs each time. The checks on the object being changed still apply. Bind a
  selected field to a local `let` before passing it. Prefer a separate statement for a mutation
  inside a match value or an inline function.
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
