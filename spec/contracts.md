# Contracts (EXPERIMENTAL)

Experimental: the syntax and messages may change before they are declared stable.

A function can say what it needs and what it promises. `run`, `test`, `build` and `--interpret` always check
it; `build --release` too, unless `--no-contracts` is given. A false clause stops the program, or fails the
current test, with FDG1028 and a message that names the clause and the values in it.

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

`isqrt(-4)` stops with `{"code":"FDG1028","message":"requires n >= 0 of isqrt failed: n = -4","line":1}`.

- `requires COND` and `ensures COND` come after the signature, before `{`, on the same line or on lines of
  their own, any number of each. COND is a bool expression of the parameters.
- `requires` is checked when the function is called: a false one is a mistake of the caller.
  `ensures` is checked when it returns: a false one is a mistake of the function.
- In `ensures`, `result` is the value the function gives, and `old(x)` the value of `x` at the call.
  `old` copies numbers and str; an array or struct is shared, so write `old(len(xs))`, not `old(xs)`.
- For `-> T?` and `-> T!`, `result` is the T, and `ensures` is checked only when there is one; a none or an
  error goes back unchecked. `-> !` and functions without a result have no `result`.
- `invariant COND` among the fields of a struct names the fields directly. It is checked when a struct
  literal is made, and when a function that assigns to a field of a parameter of that struct returns
  (`r.lo -= 1` inside `fn widen(r: Range)`). Other changes are not checked. Not in generic structs.
- The message shows the names in the clause, the sides of its comparisons and, for `ensures`, the
  arguments: numbers, bool, str and enums without values as they are, arrays and maps by their length.
- Clauses may not change anything; they may run twice when they fail. Not on shader functions.
- Recursion checks every call. `fledge outline` shows the clauses as part of the header.

## Cost

A `requires` is one test at the start of the function. `ensures` and invariants of changed parameters make
the function a small wrapper around its body; compiled code usually inlines it. The cost of the checks
themselves depends on the clauses. Measured with `build --release` on Apple M3 Ultra, 2026-12-18:
see the table in tests/contracts/README.md; `--no-contracts` removes them all.

## Habits from other languages

`fledge fix` rewrites: Eiffel's `require` and `ensure` to `requires` and `ensures`, and `Result` in a clause to
`result`; D's `in (x > 0)` and `out (r; r > 0)`, C++26's `pre(x > 0)` and `post(r: r > 0)`, Ada's
`with Pre => x > 0, Post => ...` to `requires` and `ensures`; Python's `assert x > 0, "message"` keeps the message
as a comment; Kotlin's `require(x > 0)` and Swift's `precondition(x > 0)` at the start of a body move into the
signature as `requires x > 0`.
