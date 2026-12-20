# fixed

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Signed fixed-point numbers for deterministic simulations. All operations use integers.

| Type | Format | Field | Value |
|---|---|---|---|
| `fixed.Q16` | Q16.16 | `raw: int` | raw / 65536 |
| `fixed.Q32` | Q32.32 | `raw: long` | raw / 4294967296 |

- `fixed.q16(n: int)` and `fixed.q32(n: int)` make a value from a whole number.
- `fixed.ratio16(n: int, d: int)` and `fixed.ratio32(n: long, d: long)` make the fraction n/d.
- `fixed.raw16(x: long)` and `fixed.raw32(x: i128)` take an already scaled integer.
- Use `+ - * /`, unary minus and comparisons on values of the same type.
  To get the whole part, divide `raw` by the scale.

Each operation rounds toward zero to the next representable value.
Results outside the range saturate at the nearest endpoint, including negation of the minimum.
Division by zero stops the program with FDG1002.

```
use fixed

fn main() {
	let dt = fixed.ratio32(1, 8)
	let speed = fixed.q32(12)
	assert speed*dt==fixed.ratio32(3, 2)
}
```
