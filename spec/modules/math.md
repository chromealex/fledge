# math

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

Floating-point functions and constants: `use math`, which may also be left out. All take and give `f64`, as in C's `<math.h>`; with f32 arguments they call the f32 function of C (`math.sin(x)` is `sinf`), also written `math.sinf(x)`.
`abs`, `min`, `max`, `sqrt` and `floor` are built in and work without the module; `math.sqrt(x)` and the like call the same built-ins.

| Call | Result |
|---|---|
| `math.sin(x)`, `math.cos(x)`, `math.tan(x)` | x in radians |
| `math.asin(x)`, `math.acos(x)`, `math.atan(x)` | radians |
| `math.atan2(y, x)` | angle of the point (x, y), from -PI to PI |
| `math.pow(x, y)` | x to the power y |
| `math.exp(x)`, `math.log(x)` | e to the x; natural logarithm |
| `math.log2(x)`, `math.log10(x)` | logarithms to base 2 and 10 |
| `math.ceil(x)`, `math.trunc(x)` | up; towards zero |
| `math.round(x)` | to the nearest whole number, halves away from zero: `math.round(-2.5) == -3.0` |
| `math.hypot(x, y)` | sqrt(x\*x + y\*y) without overflow |
| `math.clamp(x, lo, hi)` | x limited to lo..hi; also for int, long and str (generic: `T: ord`) |
| `math.is_nan(x)` | bool; `x != x` is the same |

Constants: `math.PI`, `math.E`, `math.INF`, `math.NAN`. `-math.INF` is the lowest f64.

- Results outside the domain give NaN (`sqrt(-1.0)`, `math.log(-1.0)`), never an error.
- To get an int, convert the rounded f64: `int(math.round(x))`.
- Results are those of the C library of the system, so the last bit may differ between Linux and macOS.
- `math.sin(x)` and `math.cos(x)` of the same `x` in one function come from one call that gives both (on
  macOS `__sincos_stret`): its last bit may differ from `sin` alone, by at most 1 ULP. Every mode does the same.

```
use math

fn distance(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
	return math.hypot(bx-ax, by-ay)
}

fn main() {
	let angle = math.atan2(1.0, 1.0)
	print(angle*180.0/math.PI)                // 45.0
	print(math.round(distance(0.0, 0.0, 3.0, 4.0)))  // 5.0
}
```
