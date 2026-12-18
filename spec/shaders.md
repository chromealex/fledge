# Shaders

GPU code in Fledge: a subset of the language, checked by the same compiler, that also runs on the CPU.
`fledge shader FILE --target msl|wgsl|spirv|hlsl [-o OUT]` writes the code for Metal, WebGPU, Vulkan or
Direct3D. `fledge run` and `fledge test` run the same functions on the CPU, so a test can check a shader.

```
struct Params {
	width: int
	height: int
	iters: int
}

@compute(64)
fn mandel(@builtin(global_invocation_id) id: uvec3, p: Params, out: [float]) {
	let i = int(id.x)
	if i >= p.width * p.height {
		return
	}
	let c = vec2(float(i % p.width) / float(p.width) * 3.0 - 2.0, float(i / p.width) / float(p.height) * 2.4 - 1.2)
	var z = vec2(0.0, 0.0)
	var n = 0
	while n < p.iters && dot(z, z) < 4.0 {
		z = vec2(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c
		n += 1
	}
	out[i] = float(n)
}

test "the center is in the set" {
	let out: [float] = array(8, 0.0)
	mandel(uvec3(6, 0, 0), Params { width: 4, height: 2, iters: 50 }, out)
	assert out[6] == 50.0
}
```

## Types

| Type | Meaning |
|---|---|
| `float`, `int`, `u32`, `bool` | 32 bits; `float` is f32 on the GPU and the CPU; on the CPU a u32 is a long kept below 2^32 |
| `vec2`, `vec3`, `vec4` | float vectors; `ivec2..4` of int, `uvec2..4` of u32, `bvec2..4` of bool |
| `mat2`, `mat3`, `mat4` | float matrices, column by column; `m[0]` is the first column |
| `texture2d`, `image2d`, `sampler` | a texture to read, an rgba32float image to write, a sampler |
| `texturecube` | a cube texture to read: six square faces, with mip levels |

- Make a vector with `vec3(1.0, 2.0, 3.0)`, `vec3(0.0)` for all lanes, `vec4(v.xyz, 1.0)`; `ivec2(v)` converts.
  A matrix: `mat4(c0, c1, c2, c3)` from columns, 16 floats column by column, or `mat4(1.0)` for the diagonal.
- Lanes: `v.x`, `v.y`, `v.z`, `v.w` or `v.r` ... `v.a`; several at once: `v.xy`, `v.zyx`, `v.xy = w`; also `v[i]`.
- `+ - * /` work lane by lane, also with a scalar on either side: `v * 2.0`. `%` for integer vectors.
  `m * v`, `v * m`, `m * m` are matrix products. `==` and `<` compare scalars only.
- Vectors and matrices are values everywhere: `let b = a` copies. In GPU code structs are values too.
- These types and functions work in every Fledge program, also without shaders, as the CPU vector math of a game.
  For now the scalar ones (`fract`, `saturate`, `u32(x)`, ...) only once the program uses a vector type.

## Functions

Lane by lane, for floats: `sin cos tan asin acos atan atan2 sinh cosh tanh exp exp2 log log2 pow sqrt
inversesqrt floor ceil fract round trunc radians degrees saturate step mix smoothstep fma`.
Also for int and u32: `abs sign min max clamp`. A scalar argument is spread over the lanes: `clamp(v, 0.0, 1.0)`,
`mix(a, b, 0.5)`, `step(0.5, v)`. Geometry: `dot length distance normalize cross reflect refract faceforward`.
Matrices: `transpose determinant`. `select(if_false, if_true, cond)`. Conversions: `int(x)`, `float(x)`, `u32(x)`.
On the GPU `pow(x, y)` with x below 0 is undefined, as in WGSL (MSL uses `powr`).

Textures: `sample(t, s, uv)` (level 0, uv from 0 to 1; `sample(t, s, uv, ivec2(dx, dy))` moves uv by a constant
offset in texels, literals from -8 to 7), `load(t, ivec2)` (a pixel; outside is undefined on the GPU,
the edge pixel on the CPU), `store(img, ivec2, vec4)`, `size(t)` as an ivec2. `sample_level(t, s, uv, level)` reads a
mip level (a float; between two levels it mixes them); `sample(cube, s, dir)` and `sample_level(cube, s, dir, level)`
read a texturecube in the direction `dir`. `gather(t, s, uv, c)` gives lane `c` (a literal 0 to 3) of the 4 pixels a
linear sample at uv would mix, in the order of WGSL's textureGather. On the CPU,
`texture2d(w, h, rgba)` makes a texture from 4 floats per pixel, row by row, `texturecube(size, levels, rgba)` a cube
(for each level the faces +x, -x, +y, -y, +z, -z), `image2d(w, h)` an image of zeros, `sampler(true)` a linear and
`sampler(false)` a nearest sampler; they clamp to the edge, `sampler(linear, true)` repeats the texture. A texture2d of the CPU has one level, and the CPU does not
filter across the edges of the faces of a cube; the GPU does, and weighs pixels and levels with fewer bits.

Bits: `bitcast_float(x)`, `bitcast_u32(x)`, `bitcast_int(x)` read the 32 bits of x as another type;
`count_ones`, `count_leading_zeros`, `count_trailing_zeros`, `reverse_bits` of an int or u32.

`array(N, x)` in GPU code, with a literal N, is an array of N items of one invocation, each set to x
(`var part = array(16, u32(0))`); it stays in its function.

## Workgroups and subgroups

A parameter `@workgroup(n) tile: [T]` of a compute shader is an array of n items shared by the invocations of a
workgroup; `barrier()` waits until every invocation of the workgroup gets there and sees what the others wrote to
it, `storage_barrier()` the same for buffers. A subgroup is the invocations that the GPU runs in lockstep (32 on
Apple GPUs): `@builtin(subgroup_invocation_id)`, `@builtin(subgroup_size)`, and `subgroup_add`,
`subgroup_inclusive_add`, `subgroup_exclusive_add`, `subgroup_min`, `subgroup_max` of a value of every
invocation, `subgroup_shuffle(x, lane)` and `subgroup_broadcast(x, lane)` (x of that lane). On the CPU an
invocation runs alone: a test passes the array of a `@workgroup` parameter, `barrier()` does nothing, and a
subgroup is that one invocation; so check such shaders on the GPU against a plain loop (tests/shaders/workgroup.fdg).

## Entry points

`@compute(x)`, `@compute(x, y)` or `@compute(x, y, z)` with the workgroup size, `@vertex`, `@fragment` before `fn`.
The names are those of WGSL. Parameters, in this order of binding:

- `@builtin(name) x: T`: `global_invocation_id`, `local_invocation_id`, `workgroup_id`, `num_workgroups` (uvec3 or
  ivec3), `local_invocation_index`, `vertex_index`, `instance_index` (int or u32), `position` (vec4, fragment),
  `front_facing` (bool).
- `@location(n) x: T`: a vertex attribute, or a fragment input.
- A struct whose fields all have `@location` or `@builtin`: the input of a fragment shader, which the vertex shader returns.
- `[T]`: a storage buffer; read-only on the GPU if the entry point never writes to it. Only entry points take arrays.
- `texture2d`, `image2d`, `sampler`.
- Anything else: a uniform buffer (a struct, vector, matrix or number).

Bindings follow the parameter order: in WGSL, SPIR-V and HLSL every resource counts (`@group(0) @binding(i)`,
descriptor set 0); in Metal buffers, textures and samplers count apart (`[[buffer(i)]]`, `[[texture(i)]]`, `[[sampler(i)]]`).
A vertex shader returns a vec4, the position, or a struct with `@builtin(position) pos: vec4` and `@location(n)`
fields; a fragment shader a vec4 (color 0) or a struct of `@location(n)` fields. A compute shader returns nothing.

```
struct VOut {
	@builtin(position) pos: vec4
	@location(0) uv: vec2
}

@vertex
fn vs(@builtin(vertex_index) i: int) -> VOut {
	let uv = vec2(float((i << 1) & 2), float(i & 2))
	return VOut { pos: vec4(uv * 2.0 - 1.0, 0.0, 1.0), uv: uv }
}

@fragment
fn fs(v: VOut, tex: texture2d, smp: sampler) -> vec4 {
	return sample(tex, smp, v.uv)
}
```

## What GPU code cannot do

Functions that run on the GPU are the entry points and all functions they call. They cannot use `str`, maps,
arrays other than the buffers of entry points and `array(N, x)`, `T?`, `T!`, `long`, `u64`, enums, `match`, `if let`,
inline functions, `for x in items`, `assert`, `print` or other built-ins with effects, `extern fn`, or recursion
(FDG0013). Parameters, also their fields, are read-only there (FDG0007). Integers wrap on the GPU but stop the
program on the CPU (FDG1017); `round` of a half rounds away from zero on the CPU and in MSL, to even in WGSL.

## Buffer layout

A struct in a buffer must have the same layout on every target, so that the CPU writes it once (FDG0014):
each field starts at a multiple of its alignment, counted from the sizes before it, and the size of the struct
is a multiple of its largest alignment (16 for a struct inside another one).

| Type | Size | Alignment |
|---|---|---|
| `float`, `int`, `u32` | 4 | 4 |
| `vec2` | 8 | 8 |
| `vec3` | 12 | 16 |
| `vec4` | 16 | 16 |
| `mat3`, `mat4` | 48, 64 | 16 |
| a struct | its size | 16 |

`bool` and `mat2` cannot be in a buffer. The error's fix adds padding fields `_pad0: float`, ... where they are
needed: `{ a: float, v: vec3 }` becomes `{ a: float, _pad0: float, _pad1: float, _pad2: float, v: vec3 }`.
In MSL a vec3 field of such a struct is a `packed_float3`, so all targets agree.

## Errors

FDG0013 code that cannot run on the GPU, in a function that runs there. FDG0014 a struct of a buffer whose layout
would differ between targets. FDG0015 a wrong attribute, entry point, builtin or location.

SPIR-V and HLSL come from the WGSL through naga (the translator of wgpu), which also validates it.

Benchmarks against hand-written MSL, WGSL, GLSL and HLSL: bench/shaders/README.md.
