# Proof of contracts

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

A function marked `@verify` is proved, not only tested: `check`, `run`, `build`, `test`, `fledge verify` and the
language server ask an SMT solver whether its contracts hold for every input. A clause that is not proved is
the compile error FDG0033, with values for which it may fail. The solver is z3 (`brew install z3`,
`apt install z3`), found in PATH or in `FLEDGE_Z3`. Without it the function gets the warning FDG2112, builds,
and its contracts are checked when it runs, as without `@verify`.

```
@verify
fn isqrt(n: int) -> int
	requires n >= 0 && n <= 1_000_000
	ensures result*result <= n && (result+1)*(result+1) > n {
	var r = 0
	while (r+1)*(r+1) <= n
		invariant r >= 0 && r*r <= n
		decreases n - r*r {
		r += 1
	}
	return r
}
```

```
@verify
fn search(xs: [int], x: int) -> int
	requires forall i in 0..len(xs) - 1: xs[i] <= xs[i + 1]
	ensures result == -1 || (0 <= result && result < len(xs) && xs[result] == x) {
	var lo = 0
	var hi = len(xs)
	while lo < hi
		invariant 0 <= lo && lo <= hi && hi <= len(xs)
		decreases hi - lo {
		let mid = lo + (hi - lo) / 2
		if xs[mid] == x {
			return mid
		}
		if xs[mid] < x {
			lo = mid + 1
		} else {
			hi = mid
		}
	}
	return -1
}
```

## What is proved

- Each `ensures` at each return, and each `requires` of each call in the function.
- Each `assert`, which then also helps what follows.
- No int or long arithmetic leaves its range (an int would stop with FDG1017, a long would wrap), no `/` or `%`
  divides by zero, no index is out of range (FDG1001), no `pop` takes from an empty array.
- Loops: each `invariant` holds when the loop starts and after every round. `decreases X` of a `while`: X is at
  least 0 in a round and smaller after it, so the loop ends. A `for` always ends.
- Recursion: `decreases X` after the signature of a function, as `fn f(n: int) -> int requires n >= 0
  decreases n`: X is at least 0 and smaller at each call of the function by itself, so it ends. Without it, a
  recursive function is proved only for the runs that end.

## Quantifiers

`forall i in a..b: COND` holds when COND holds for every i from a to b-1; `exists i in a..b: COND` when it holds
for one. They are `all(range(a, b), i => COND)` and `any(...)`, so they can stand in any expression and are also
checked when the program runs. `forall` and `exists` are no keywords; elsewhere they are names.

## Arrays

Arrays of int, long and bool are shared: a change through one name is seen through every name of the same
array. Two array parameters may be one array, unless the function shows otherwise, so after `a[0] = 1` and
`b[0] = 2`, `a[0] == 1` is not proved. Arrays made in the function (`[1, 2]`, `array(n, x)`, `copy(xs)`,
`range(a, b)`) are new. A call changes the arrays it is given when the function called may change them (it stores
to an item, pushes, pops, or passes the array on); afterwards only its `ensures` are known about them.

A loop is known only by its invariants: after it, and in its body, a variable that the body assigns is known only
by what they say. A call is known only by the contract of the function called, not by its body.

## Loop clauses

`invariant COND` and `decreases X` stand after the head of a `while` or `for` (also `for n`), before `{`, any
number of each, on lines of their own or on the same line. In `for i in a..b`, `i` in an invariant is the next
value of the loop: `a` when it starts and `b` when it ends, as in `for i in 0..n invariant s == i * (i - 1) / 2`.
The words are no keywords; elsewhere they are names. Outside `@verify` functions loop clauses are not checked yet.

## Structs and enums

Fields of int, long, bool and enums without values can be read, stored and named in clauses (`r.lo`). A struct
is shared like an array, so a store through one name is seen through all. Its `invariant` is proved where a
literal is made and after each store, and known of every struct the function is given or gets back from a call,
and after a call or a loop that may store to fields. `match` works on ints and enums without values, also as the
value of a `let`; `Light.Red` names a value in a clause.

```
struct Range {
	lo: int
	hi: int
	invariant lo <= hi
}

@verify
fn grow(r: Range, d: int)
	requires d >= 0 && r.hi < 1000 && d < 1000
	ensures r.hi == old(r.hi) + d {
	r.hi += d
}
```

## T?, T! and enums with values

`?`, `??`, `if let`, `== none`, `fail` and `match` with names work. The `ensures` of a function that returns a
`T?` or `T!` hold when it gives a value, which is `result`; a none or an error is not looked into, as when the
program runs. Values of a variant are values like any other: numbers, structs, enums, not arrays or maps.

```
@verify
fn find(xs: [int], x: int) -> int?
	ensures 0 <= result && result < len(xs) && xs[result] == x {
	for i in 0..len(xs) {
		if xs[i] == x {
			return i
		}
	}
	return none
}
```

## Value structs

A `value struct` of numbers, bools, enums without values and other value structs is its fields: a copy is a
value of its own, `v.x = 1` and `v.a.b += 1` give the variable a new one, and its `invariant` is proved there and
where a literal is made. Arrays of value structs are not supported yet.

## Maps

Maps whose keys are int, long or an enum without values, and whose values are numbers, bools, enums, structs or
str (only passed on). A map is shared like an array. `m[k]` must find its key; `has(m, k)` and `len(m)` can stand in
clauses; `get`, `remove`, `keys` and `copy` work. `{str: int}` and other keys are FDG0034.

```
@verify
fn squares(n: int) -> {int: int}
	requires n >= 0 && n <= 1000 {
	let m: {int: int} = {}
	for i in 0..n
		invariant len(m) == i
		invariant forall j in 0..i: has(m, j) && m[j] == j * j
		invariant forall j in i..n: !has(m, j) {
		m[i] = i * i
	}
	return m
}
```

## Globals

A global may have any value when the function starts; clauses name it like a parameter, also in `old(x)`:
`ensures frame == old(frame) + 1`. A call forgets the globals that the function called, or anything it calls,
may give a new value or whose array or map it may change; others keep what is known of them. A call of a
function value may change any global. Globals of types this version does not know are FDG0034 where they are
used.

## Limits of this version

- Values of the function: int, long, bool, structs, value structs, enums, `T?`, `T!`, arrays of numbers, bools
  and enums without values, maps with int or enum keys; str only passed on (`print`, `str(x)`, `+`). Floats,
  arrays of anything else, maps with str keys, function values and parallel code are FDG0034 in a `@verify`
  function: move such code to a function without `@verify` and give it a contract.
- `for x in items` works when its body changes no array of its kind; its invariants, and those of `for n`, cannot
  name the position, so use `for i in 0..len(items)` for them.
- Values of a type that the program deletes somewhere (`delete x`, spec/delete.md) are FDG0034, since a use
  after `delete` (FDG1035) is not followed yet.
- Clauses use parameters, globals, `result`, `old(x)`, numbers, `+ - * / %`, comparisons, `&& || !`, `len`,
  `has`, items `xs[i]` and `m[k]`, fields, `forall`, `exists`, `abs`, `min` and `max`. Their arithmetic is
  mathematical: when the program runs, a clause like `result*result <= n` is still computed as an int. `old(x)`
  cannot name a variable of `forall`, as it is taken when the function starts.
- Recursion through two or more functions is not checked to end.
- A call trusts the `ensures` of the function called. That function is proved too when it is `@verify`;
  otherwise its `ensures` are checked when it runs, except in `build --release` without `--contracts=all`.
- Proofs end at the source: the compiler, the C compiler and the runtime are trusted, as in Dafny or Verus.
- Each obligation may take the solver 10 seconds; one that takes longer is FDG0033 "not proved in time".
- `FLEDGE_VERIFY=off` leaves out the proofs, for a quick build.

## Cost

Only `@verify` functions cost anything: one z3 process per function, as many at a time as there are cores.
`fledge check examples/verified.fdg` (4 functions) takes about 0.02 s; 100 such functions about 0.1 s, against
0.01 s without the proofs (Apple M3 Ultra, load ~15, 2026-12-21). Compiled programs are the same as without
`@verify`: proved clauses are still checked when they run.
