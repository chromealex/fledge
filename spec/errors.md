# Optional values and errors

A value that may be missing has type `T?`. A function that can fail returns `T!`.
There are no exceptions and no null: the type says what can go wrong, and the checker makes you handle it.

## T?: a value or none

```
fn find(xs: [int], x: int) -> int? {
	for i in 0..len(xs) {
		if xs[i] == x {
			return i          // an int becomes an int? where one is expected
		}
	}
	return none
}

let xs = [3, 7]
let m: str? = none            // `none` needs a known type
if let i = find(xs, 7) {      // i is an int here
	print(i)
} else {
	print("missing")
}
let i = find(xs, 7) ?? -1     // the value, or -1
```

- A `T` becomes a `T?` by itself in a `let` with a type, an assignment, an argument, a field, an array item, a map value and a `return`.
- A `T?` is never used as a `T`: `x + 1` on an `int?` is an error. Get the value with `if let`, `??`, `?` or `match`.
- `match` on a `T?` has the arms `some(x)` and `none`.
- `T` may be any type except another `T?` or `T!`: `[int?]`, `{str: str?}`, `Point?` and `[str]?` are fine.

## T!: a value or an error

```
fn half(n: int) -> int! {
	if n % 2 != 0 {
		fail("odd: " + str(n))    // returns the error
	}
	return n / 2                  // an int becomes the int! result
}

fn quarter(n: int) -> int! {
	let h = half(n)?              // the value, or return the error at once
	return half(h)?
}
```

- `T!` holds a str as the error. `T!E` holds an enum E of your own: `fn parse(s: str) -> int!ParseError`, then `fail(BadDigit(c))`.
- `-> !` and `-> !E` are for a function that gives nothing but can fail. It succeeds when it reaches its end or a plain `return`.
- `fail(x)` is a statement. It also works as an arm of a `match` that gives a value: `0 => fail("zero")`.
- A call of a function that returns `T!` cannot stand alone and drop its error: write `f()?`, or handle it.

## Handling them

| Written | Meaning |
|---|---|
| `if let x = r { ... } else e { ... }` | x is the value; e is the error (leave out `e` if not needed; a `T?` has none) |
| `if let _ = save() { ... }` | for a `!` without a value |
| `r ?? d` | the value, or `d` when r is none or an error; `d` is computed only then |
| `r?` | the value, or return the none or error from the function at once |
| `r == none`, `r != none` | whether a `T?` is none |
| `match r { ok(x) => ..., err(e) => ... }` | both cases; `some(x)` and `none` for a `T?` |

- `?` works anywhere in an expression; in an inline function only when that is a value of a fn type that returns
  a `T?` or `T!`, not in an argument of `map`, `filter` and the like. Its function must return a `T?` for a `T?`,
  and a `T!` with the same error for a `T!E`. Any `T!E` goes into a `T!`: the error becomes the name of its variant.
- In `main` and in tests, `?` on an error and `fail(x)` stop with runtime error FDG1018 and the message:
  the str, the variant name of an enum, or `none`.
- `??` groups to the right and binds tighter than comparisons: `a ?? b ?? 0 == 3` is `(a ?? (b ?? 0)) == 3`.

## Example

```
enum ParseError { Empty, BadDigit(int) }

fn parse(s: str) -> int!ParseError {
	if len(s) == 0 {
		fail(Empty)
	}
	var n = 0
	for c in s {
		if c < '0' || c > '9' {
			fail(BadDigit(c))
		}
		n = n * 10 + c - '0'
	}
	return n
}

fn total(words: [str]) -> int! {
	var sum = 0
	for w in words {
		sum += parse(w)?          // an error here is the text "Empty" or "BadDigit"
	}
	return sum
}

fn main() {
	if let t = total(split(read_input(), " ")) {
		print(t)
	} else e {
		print("not a number: " + e)
	}
}
```

## Habits from other languages

`fledge fix` rewrites these: `Option<T>` to `T?`, `Result<T, E>` to `T!E` (`T!` for a String error),
`null`, `nil` and `None` to `none`, `Some(x)` and `Ok(x)` to `x`, `return Err(e)` and `throw e` to `fail(e)`,
`x.unwrap()` to `x?`, `x.unwrap_or(d)` to `x ?? d`, `if let Some(x) = r` to `if let x = r`, Swift's `try f()` to `f()?`.
`try { ... } catch` is FDG0003 without a fix: there are no exceptions.
