# linear

All numbers here are `fixed.Q32` and every result is the same on every platform; for f32 there is the standard module `vector`, for SIMD `simd`.

Vectors, quaternions and matrices for [Fledge](https://github.com/chromealex/fledge), with systems of equations,
curves and numeric methods in modules of their own. Made for simulations that must run the same everywhere, such as
games in lockstep. Integers only; the package requests no capabilities.

```fdg
use fixed
use linear

fn main() {
	let up = linear.v3(fixed.q32(0), fixed.q32(1), fixed.q32(0))
	let ahead = linear.v3(fixed.q32(0), fixed.q32(0), fixed.q32(5))
	if let q = linear.turn(up, fixed.ratio32(1, 4)) {   // a quarter turn
		let v = q*ahead
		print(whole(round(v.x)))                        // 5
		let far = linear.length(v+up*fixed.q32(12))
		print(text(round(far)))                         // 13.0
	}
}
```

Angles are in turns: 1 is a full circle. Values saturate at the range of Q32, about 2 billion either way. A function
whose result may not exist, such as an inverse, gives `none`.

## `use linear`

`Vec2`, `Vec3`, `Vec4` and `Quat` have fields `x`, `y`, `z`, `w`; `Mat3` and `Mat4` have the columns `x`, `y`, `z`, `w`.

| Call | Result |
|---|---|
| `v2(x, y)`, `v3(x, y, z)`, `v4(x, y, z, w)` | a vector; `+ -` between vectors, `* /` by a Q32 |
| `dot(a, b)`, `length(a)`, `normalize(a)` | for vectors and quaternions; a zero vector stays zero |
| `cross(a, b)`, `lerp(a, b, t)` | for `Vec3`; t is kept between 0 and 1 |
| `toward(from, to, step)` | from, moved by at most step |
| `still()`, `turn(axis, turns)`, `look(forward, up)` | a `Quat`: no rotation, one around an axis, one that looks forward |
| `a*b`, `back(q)`, `q*v` | b first and then a; the way back; v turned |
| `nlerp(a, b, t)`, `slerp(a, b, t)` | between two rotations the short way; slerp at even speed |
| `axes(q)`, `rotation(m)` | a quaternion as `Mat3` and back |
| `one3()`, `one4()`, `m*v`, `m*n` | the matrix that changes nothing; products |
| `transpose3(m)`, `transpose4(m)`, `inverse3(m)`, `inverse4(m)` | |
| `place(at, q, scale)`, `unplace(at, q, scale)` | the `Mat4` that scales, turns and moves; its inverse |
| `point(m, p)`, `direction(m, d)` | a point or a direction moved by such a matrix |

## `use linear/solve`

A `Matrix` of any size up to 1024 rows and columns, with its `cells` row after row. Values above 2^30 give `none`.

| Call | Result |
|---|---|
| `solve(a, b)`, `least_squares(a, b)` | x with a*x = b; the nearest x when there are more rows than columns |
| `lu(a)`, `lu_solve(f, b)`, `qr(a)`, `cholesky(a)` | the parts of a, to solve many times |
| `inverse(a)`, `determinant(a)`, `multiply(a, b)`, `transpose(a)`, `identity(n)`, `column(values)` | |
| `residual(a, x, b)` | the largest difference between a*x and b |
| `largest_eigen(a, start, rounds, tolerance)` | the eigenvalue of largest size of a symmetric matrix |

## `use linear/curve`

| Call | Result |
|---|---|
| `hermite(a, b, from_a, to_b, t)`, `catmull_rom(a, b, c, d, t)` | curves through points; `hermite_speed`, `catmull_rom_speed` |
| `b_spline(a, b, c, d, t)`, `bezier(a, b, c, d, t)` | curves near points |
| `ease(t, way)` | `Ease.Line`, `SlowStart`, `SlowEnd`, `SlowBoth`, `Smooth`, `Smoother` |
| `lengths(curve, parts)`, `at_length(sums, far)` | to move along a curve at even speed |

## `use linear/numeric`

| Call | Result |
|---|---|
| `integrate(f, a, b, steps)` | the area below f |
| `root(f, a, b, tolerance, rounds)` | where f is 0 between a and b |
| `euler`, `midpoint`, `runge_kutta(f, t, y, dt)` | one step of y with the speed f(t, y) |
| `verlet(now, before, acceleration, dt)` | the next position of a body |

Run `fledge test linear.fdg` to check the package. MIT license.
