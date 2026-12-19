# prop

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Property tests: `use prop`, then draw values in a `test`. `fledge test` runs such a test 100 times with other
values; when one fails, it shrinks the values to a small case and reports it.

| Call | Result |
|---|---|
| `prop.any(T)` | a value of any type without functions: numbers, bool, str, arrays, maps, `T?`, your structs and enums |
| `prop.int(a, b)`, `prop.long(a, b)`, `prop.f64(a, b)` | a number from a to b, both included |
| `prop.text(chars, max)` | a str of up to max bytes, each one of the bytes of chars |
| `prop.pick(items)` | one item of a non-empty array |
| `prop.list(max, gen)` | up to max values of `gen`, a function of yours: `fn even() -> int` |
| `prop.cases(n)` | this test runs n times instead of 100 |
| `prop.assume(ok)` | drops the case when ok is false; it counts neither as passed nor as failed |
| `prop.note(s)` | shows s with the values of a failing case |

- Numbers are mostly small, often edges (0, -1, largest, smallest), finite for f64 and f32.
- A generator of your own is a function that calls these; it shrinks as well.
- A failing test adds `"seed"`, `"case"`, `"shrinks"` and `"input"`: each drawn value as Fledge writes it,
  `["[0, 0]"]`. `fledge test --seed N` runs the same cases again (else each run takes new values);
  `--cases N` sets the default count.
- Only the first and the shrunk case print.
- Outside `fledge test` (`fledge run`, `build`) values come from the seed 0, the same in every mode; `prop.assume(false)` stops there (FDG1008).

```
use prop

struct Item {
	name: str
	qty: u8
}

fn even() -> int {
	return prop.int(0, 50) * 2
}

test "reverse twice gives the list" {
	let xs = prop.any([Item])
	let ys = copy(xs)
	reverse(ys)
	reverse(ys)
	assert len(ys) == len(xs) && all(range(0, len(xs)), i => xs[i].name == ys[i].name)
}

test "halves of even numbers" {
	prop.cases(500)
	let n = even()
	let i = prop.int(0, 9)
	prop.assume(i != 0)
	assert n / 2 * 2 == n
}
```
