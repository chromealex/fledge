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

Functions of `Q32`. When the argument is a `Q32`, `sqrt(x)` is short for `fixed.q32_sqrt(x)`, and so on:

| Call | Result |
|---|---|
| `abs(x)`, `min(x, y)`, `max(x, y)`, `clamp(x, low, high)` | a `Q32` |
| `floor(x)`, `round(x)` | a whole `Q32`: not above x; nearest, away from zero at a half |
| `lerp(a, b, t)` | from a (t = 0) to b (t = 1); t is kept between 0 and 1 |
| `sqrt(x)` | 0 for a negative x |
| `sin_turns(t)`, `cos_turns(t)`, `tan_turns(t)` | t in turns: 1 is a full circle, 1/4 a right angle |
| `atan2_turns(y, x)` | the angle of (x, y), above -1/2 and at most 1/2 |
| `asin_turns(x)`, `acos_turns(x)` | x is first kept between -1 and 1 |
| `whole(x)`, `float(x)` | the whole part as int; the nearest f64 |
| `text(x)` | the shortest decimal text that `parse32` reads as x again |

- `fixed.parse32(s: str)` gives the value nearest to a text such as `-1.25`, or none (`Q32?`).
- `fixed.isqrt(n: u128)` is the whole square root, a u64.

Each operation and `sqrt` round toward zero to the next representable value; `lerp` adds `(b-a)*t`, rounded so, to a; the functions of angles give the
nearest one (next to a tie perhaps its neighbour), `tan_turns` one of the nearest two while the result is below 16.
Results outside the range saturate at the nearest endpoint, including negation of the minimum.
Division by zero stops the program with FDG1002.

```
use fixed

fn main() {
	let dt = fixed.ratio32(1, 8)
	let speed = fixed.q32(12)
	assert speed*dt==fixed.ratio32(3, 2)
	let height = fixed.q32(2)*fixed.q32_sin_turns(fixed.ratio32(1, 12))
	assert fixed.q32_text(height)=="1.0"
}
```
