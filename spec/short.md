# Short forms: scripts, one-value functions, `c ? a : b`, standard modules without `use`, `args`, `print(a, b)`, `for n`, `a; b`

Eight ways to write less, for small programs and small functions. Each is the same as a longer form, and every
backend runs it the same way.

## A script: statements without `fn main`

A file without `fn main` may have statements at the top level. They run in their order, as the body of `main`.

```
fn fib(n: int) -> int = n<2 ? n : fib(n-1)+fib(n-2)

let n = 30
print(fib(n))
for i in 0..3 {
	print(i)
}
```

- Items (`fn`, `struct`, `enum`, `const`, `test`, ...) may stand between the statements; they are not run.
- A top-level `let` or `var` that a function, a test or a global uses stays a global (spec/globals.md): it is set
  before `main` runs, in the order of the globals, and so may not use a local of the script. The others are locals
  of `main`, set where they stand.
- A file with `fn main` has no statements at the top level (FDG0002).
- A top-level `if` on `target` or `feature(...)` is conditional compilation (spec/conditional.md); any other `if`
  is a statement.
- In a file that another file uses, the statements are that file's own `main`, which runs only when the file is
  the program itself.

## A function of one value: `fn f(x: int) -> int = value`

```
struct V {
	x: f64
	y: f64
}

fn add(a: V, b: V) -> V = V { x: a.x+b.x, y: a.y+b.y }
fn sign(x: int) -> str = match x>0 {
	true => "plus"
	false => "minus"
}
fn show(v: V) = print($"{v.x},{v.y}")

fn main() {
	show(add(V { x: 1.0, y: 2.0 }, V { x: 3.0, y: 4.0 }))
	print(sign(-2))
}
```

- `-> T = value` is `-> T { return value }`. The result type is written: nothing infers it.
- Without `-> T` the value is a call that gives nothing, and the function returns nothing: `fn show(v: V) = print(v.x)`.
  A call that gives a value needs the type: `fn last(a: [int]) = pop(a)` is FDG0008. To drop the value, write a body:
  `fn drop_last(a: [int]) { pop(a) }`.
- Generic functions, `requires`, `ensures` and functions of an `impl` take it too: `fn first[T](xs: [T]) -> T = xs[0]`.

## A value chosen by a condition: `c ? a : b`

```
fn label(n: int) -> str {
	let kind = n<0 ? "negative" : n==0 ? "zero" : "positive"
	return $"{n} is {kind}"
}

fn main() {
	print(label(-4))
	print(len([1, 2, 3])>2 ? 1.5 : 0.5)
}
```

- `c` must be a bool. Only the chosen side runs. `a` and `b` have one type, as the arms of a `match`.
- It binds looser than every operator, and groups to the right: `a ? b : c ? d : e` is `a ? b : (c ? d : e)`.
- It stands anywhere a value does: in arguments, fields, `$"..."` holes. It is written on one line, or inside `( )`.
- `x?` alone still passes on a none or an error (spec/errors.md); `?` followed by a value on the same line and
  then `:` is this form.

## A standard module without `use`

`json.parse(text)` in a file without `use json` uses the standard module json, as if the line stood at the top.

- Not when the file has a name of its own that is spelled the same: `let time = 5`, a parameter or field `log: str`,
  `fn json()`, a lambda `x => ...`. Then `time.now()` is the field or method of that value, and the module needs
  `use time as clock`.
- Not when the program has its own file of that name (json.fdg): `use json` loads that file, as always.
- Not for the modules that hand out C pointers: `c`, `objc`, `com`, `js`, `gl`, `vk`, `webgl` and `webgpu` need their
  `use` line, so that the file shows it reaches outside Fledge.
- A `use` line of its own still works, and is needed for `use json as j`.

## `args` without parentheses

`args` is `args()`, the arguments of the program: `read_file(args[0])`. A name `args` of the file's own comes first.

## `print(a, b)`

`print` of several values writes them on one line with a space between, as Python's `print`:
`print(len(xs), total)` is `print($"{len(xs)} {total}")`.

## A loop that runs n times: `for n { }`

`for n { }` is `for _ in 0..n { }`: the count is worked out once, before the loop, and a count of 0 or below runs
the body no time. The count is an int or a long, any expression: `for len(xs)*2 { }`. A loop with a condition is
`while`: `for i<3 { }` gets FDG0003 with that fix.

## Two statements on one line: `a; b`

`;` separates statements that are short and belong together: `var rows = 0; var total = 0`,
`for r in q { rows += 1; total += r.n }`. A line break or `}` ends a statement without one: a `;` at the end of a
line or before `}` is FDG0003, and `fledge fmt` takes it away. `fledge fmt` keeps the lines as they are written and
puts one blank after a `;` and none before it.
