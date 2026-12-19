# vector: camera, transforms, quaternions

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

For graphics and games, on the built-in types `vec2`, `vec3`, `vec4` and `mat4`: operators (`a + b`, `v * 2.0`,
`m * v`, `m * m`), swizzles (`v.xy`, `v.zyx`), `dot`, `cross`, `length`, `normalize`, `mix`, `transpose`,
`determinant` and the rest need no `use`; they are the same in shaders (`fledge spec shaders`).
Vectors and matrices are values: `let b = a` copies. Matrices are column-major as in OpenGL; `m[3]` is a column.
A quaternion is a vec4: (x, y, z) the axis times sin(angle / 2), w cos(angle / 2).

| Call | Result |
|---|---|
| `identity()`, `inverse(m)` | mat4; no inverse gives zeros |
| `translation(v)`, `scaling(v)`, `rotation(q)` | mat4 |
| `perspective(fov_y, aspect, near, far)` | OpenGL, right-handed, depth -1 to 1, radians |
| `ortho(left, right, bottom, top, near, far)` | orthographic |
| `look_at(eye, target, up)` | camera |
| `transform_point(m, p)`, `transform_dir(m, d)` | vec3: m * (p, 1) divided by w; m * (d, 0) |
| `quat_identity()`, `quat_axis_angle(axis, angle)` | vec4 |
| `quat_mul(a, b)`, `quat_inverse(q)` | b turns first; normalize with `normalize(q)` |
| `rotate(q, v)`, `slerp(a, b, t)` | v turned by q; between two turns |

```
use vector

fn main() {
	let turn = vector.rotation(vector.quat_axis_angle(vec3(0.0, 1.0, 0.0), 0.5))
	let mvp = vector.perspective(1.0, 1.5, 0.1, 100.0)*turn
	let p = vector.transform_point(mvp, vec3(1.0, 1.0, -5.0))
	print(p.x)
}
```
