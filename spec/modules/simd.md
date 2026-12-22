# simd

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

	Vectors of numbers that one instruction of the processor works on. They are values, like numbers: copied, never
shared. Each lane follows the rules of its number type (spec/numbers.md), so every mode gives the same bits; release
builds and `fledge run` give C and Cranelift straight-line code of the lanes, which they turn into vector instructions.

	| Type|Lanes|Comparisons give |
	|---|---|---|
	| `simd.f64x2`, `simd.f64x4` | 2 or 4 of f64|`simd.f64x2_mask`, `simd.f64x4_mask` |
	| `simd.f32x4`, `simd.f32x8` | 4 or 8 of f32|`simd.f32x4_mask`, `simd.f32x8_mask` |
	| `simd.i64x2`, `simd.i32x4` | 2 of long, 4 of int|`simd.i64x2_mask`, `simd.i32x4_mask` |
	| `simd.u8x16` | 16 of u8|`simd.u8x16_mask` |

	- `simd.f64x4(a, b, c, d)` makes a vector; `simd.f64x4(x)` has x in every lane. The same for each type.
	- `simd.f64x4_load(a, i)` reads items i to i+3 of an array; `store(v, a, i)` writes them. Both stop with FDG1001
when an item is outside the array.
	- `+ - * /` of two vectors, or of a vector and a number of its lane type, lane by lane; unary `-`; `==` is true
when all lanes are equal. Integer lanes stop on overflow (FDG1017) and division by zero (FDG1002) as an int does.
	- `v[i]` is lane i, from 0 (FDG1001 outside). A vector does not change: make a new one.
	- `u8x16` has `+ -` and the bitwise `& | ^`; a lane is read as an int and must fit in 0..255 (FDG1017).
`shuffle(v, idx)` gives lane `v[idx[k]]` in lane k: a table lookup or a permutation in one instruction (`tbl` on
ARM64). An index past 15 stops with FDG1001.
	- `sum(v)` adds the lanes from the first; `min(a, b)`, `max(a, b)`, `abs(v)`, and for floats `sqrt(v)` and
`floor(v)` work lane by lane (`abs` not for u8x16).
	- `lt(a, b)`, `le`, `gt`, `ge`, `eq` and `ne` compare lane by lane and give a mask. `select(m, a, b)` takes the
lanes of a where the mask is true, else of b; `any(m)`, `all(m)` and `count(m)` read it; `&`, `|` and `~`
combine masks, and `m[i]` is one lane.

	Calls whose first value is a vector or mask need no `simd.`: `sum(v)` is `simd.f64x4_sum(v)`.

	```
use simd

fn main() {
	let xs = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]
	var total = simd.f64x4(0.0)
	var i = 0
	while i+4<=len(xs) {
		let v = simd.f64x4_load(xs, i)
		total = total+select(gt(v, simd.f64x4(2.0)), v*v, v)
		i += 4
	}
	assert sum(total)==3.0+9.0+16.0+25.0+36.0+49.0+64.0
}
```
