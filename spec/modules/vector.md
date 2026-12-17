# vector: vectors, matrices, quaternions

For graphics and games. Numbers are `float`. Functions return new values, never change arguments.

Types: `Vec2 {x, y}`, `Vec3 {x, y, z}`, `Vec4 {x, y, z, w}`, `Quat {x, y, z, w}`,
`Mat4 {xx, xy, xz, xw, yx, ..., ww}`: column-major as in OpenGL, translation in `wx, wy, wz`.

Vector functions end in the size 2, 3 or 4: `vec3(x, y, z)`, `add3(a, b)`, `sub3`, `mul3` (item by item),
`scale3(a, s)`, `dot3`, `length3(a)`, `distance3(a, b)`, `normalize3(a)` (zero stays zero), `lerp3(a, b, t)`.
`cross(a, b)` is for Vec3 only.

| Call | Result |
|---|---|
| `identity()`, `matmul(a, b)`, `transpose(m)`, `inverse(m)` | a * b applies b first; no inverse gives zeros |
| `translation(v)`, `scaling(v)`, `rotation(q)` | Mat4 |
| `perspective(fov_y, aspect, near, far)` | OpenGL, right-handed, depth -1 to 1, radians |
| `ortho(left, right, bottom, top, near, far)` | orthographic |
| `look_at(eye, target, up)` | camera |
| `transform(m, v)`, `transform_point(m, p)`, `transform_dir(m, d)` | m * Vec4; Vec3 as (p, 1) divided by w; as (d, 0) |
| `quat_identity()`, `quat_axis_angle(axis, angle)` | Quat |
| `quat_mul(a, b)`, `quat_inverse(q)`, `quat_normalize(q)` | b turns first |
| `rotate(q, v)`, `slerp(a, b, t)` | v turned by q; between two turns |

```
use vector

fn main() {
    let turn = vector.rotation(vector.quat_axis_angle(vector.vec3(0.0, 1.0, 0.0), 0.5))
    let mvp = vector.matmul(vector.perspective(1.0, 1.5, 0.1, 100.0), turn)
    let p = vector.transform_point(mvp, vector.vec3(1.0, 1.0, -5.0))
    print(p.x)
}
```

Each result is a new struct: a loop that keeps millions should set fields, `p.x += v.x`.
