# Shaders

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

GPU code in Fledge: a subset of the language, checked by the same compiler, that also runs on the CPU.
`fledge shader FILE --target msl|wgsl|spirv|hlsl|hlsl50|hlsl30|glsl|webgl2 [--entry NAME] [-o OUT]` writes the code for Metal,
WebGPU, Vulkan, Direct3D or OpenGL ES / WebGL2 (see GLSL ES below). `fledge run` and `fledge test` run the same functions on the CPU, so a test can check a shader.

Use `--target spirv --entry scale --entry-main -o scale.spv` for a host that expects `main`.
This renames only the exported SPIR-V entry. Without `--entry-main` it keeps its name.

```
struct Params {
	width: int
	height: int
	iters: int
}

@compute(64)
fn mandel(@builtin(global_invocation_id) id: uvec3, p: Params, out: [float]) {
	let i = int(id.x)
	if i>=p.width*p.height {
		return
	}
	let c = vec2(float(i%p.width)/float(p.width)*3.0-2.0, float(i/p.width)/float(p.height)*2.4-1.2)
	var z = vec2(0.0, 0.0)
	var n = 0
	while n<p.iters&&dot(z, z)<4.0 {
		z = vec2(z.x*z.x-z.y*z.y, 2.0*z.x*z.y)+c
		n += 1
	}
	out[i] = float(n)
}

test "the center is in the set" {
	let out: [float] = array(8, 0.0)
	mandel(uvec3(6, 0, 0), Params { width: 4, height: 2, iters: 50 }, out)
	assert out[6]==50.0
}
```

## Game editors

The experimental editor plugins build a compute shader from a local `.fdg` file.
Try the [four-value example](https://github.com/chromealex/fledge/blob/main/editors/shaders/scale.fdg) with entry `scale`.
One group doubles the four floats in the storage buffer. The expected output is 2, 4, 6, 8.

| Editor | Install and build | Output |
|---|---|---|
| Unity 6 | [Package Manager](https://github.com/chromealex/fledge/tree/main/editors/unity) | HLSL in a `.compute` asset |
| Unreal Engine 5 | [Project plugin](https://github.com/chromealex/fledge/tree/main/editors/unreal/FledgeShaders) | HLSL in a `.usf` file |
| Godot 4 | [Editor add-on](https://github.com/chromealex/fledge/tree/main/editors/godot) | SPIR-V through SPIRV-Cross to a `.glsl` resource |

Choose the compiler and entry in the editor and rebuild after source changes.
These tools generate compute code. The game binds resources and dispatches work.
For a file with several entries, `--entry` selects one on every target. A missing name leaves the output untouched.

## Runtime compute

EXPERIMENTAL: `fledge_shader` in include/fledge.h compiles shader source inside a game, for every target and without a
disk, also as a small library of its own (spec/embedding.md, "Shaders at run time").

[Godot](https://github.com/chromealex/fledge/tree/main/editors/godot) can load the SPIR-V bytes
directly into a local RenderingDevice and cache the compute pipeline.
The [macOS example](https://github.com/chromealex/fledge/tree/main/editors/metal) compiles trusted
Fledge source inside the host. In Unity on macOS, call `FledgeMetal.Preload` during loading and
poll the ticket once per frame. Keep the previous pipeline until its replacement is ready.
An optional private directory stores Metal binary archives across launches. A cache miss or
a damaged entry falls back to compilation. Keep only trusted source and cache files.
The [Unreal C++ example](https://github.com/chromealex/fledge/tree/main/editors/unreal/FledgeShaders/Examples/Mac) runs the bridge on a worker.
Both examples dispatch one float buffer and read it back. They do not replace the engine renderer.
On a cache miss the graphics driver still has to prepare the pipeline.

## Types

| Type | Meaning |
|---|---|
| `float`, `int`, `u32`, `bool` | 32 bits; `float` is f32 on the GPU and the CPU; on the CPU a u32 is a long kept below 2^32; outside of GPU code a u32 item or field is read as a plain long, so `p.n*2` does not wrap until it goes into a u32. In GPU code a number from 2^31 to 2^32 is a u32, also next to an int, and one beyond that a long: `k*2654435761` wraps, as in a hash. Compared with an int (`k<3000000000`) the value of the number counts, and in a sum of ints and numbers that goes into a long that of the sum. Numbers alone are computed exactly. A variable that holds a u32 is one: with `let z = 3000000000`, `z*2` wraps. `x << n` and `x >> n` have the type of x, n is an int or u32, and only its low 5 bits count (6 for a `long` or `u64`) |
| `vec2`, `vec3`, `vec4` | float vectors; `ivec2..4` of int, `uvec2..4` of u32, `bvec2..4` of bool |
| `mat2`, `mat3`, `mat4` | float matrices, column by column; `m[0]` is the first column |
| `texture2d`, `image2d`, `sampler` | a texture to read, an rgba32float image to write, a sampler |
| `texturecube` | a cube texture to read: six square faces, with mip levels |
| `texture2d_array`, `texture3d` | layers of 2D textures, and a 3D texture, to read |
| `depth2d`, `depth2d_array`, `sampler_cmp` | depth textures and a comparison sampler, for shadows |
| `long`, `u64` | 64-bit integers: i64 and u64 on the GPU, where the target has them (MSL, SPIR-V, HLSL); they wrap |
| `f16`, `half2`, `half3`, `half4` | 16-bit floats and their vectors (below) |
| `acceleration_structure`, `ray_query` | a scene of triangles and a query of a ray through it (EXPERIMENTAL, below) |
| `dispatch_args`, `draw_args`, `draw_indexed_args` | structs of the arguments of indirect dispatches and draws |

- Make a vector with `vec3(1.0, 2.0, 3.0)`, `vec3(0.0)` for all lanes, `vec4(v.xyz, 1.0)`; `ivec2(v)` converts.
  A matrix: `mat4(c0, c1, c2, c3)` from columns, 16 floats column by column, or `mat4(1.0)` for the diagonal.
- Lanes: `v.x`, `v.y`, `v.z`, `v.w` or `v.r` ... `v.a`; several at once: `v.xy`, `v.zyx`, `v.xy = w`; also `v[i]`.
  An i without a lane stops the program on the CPU (FDG1001); on a GPU the result is undefined, as for buffers.
- `+ - * /` work lane by lane, also with a scalar on either side: `v * 2.0`. `%` for integer vectors.
  `m * v`, `v * m`, `m * m` are matrix products. `==` and `<` compare scalars only.
- Vectors and matrices are values everywhere: `let b = a` copies. In GPU code structs are values too.
- These types and functions work in every Fledge program, also without shaders, as the CPU vector math of a game.
  For now the scalar ones (`fract`, `saturate`, `u32(x)`, ...) only once the program uses a vector type.
- `f16` is a 16-bit float: `half` in MSL, `f16` in WGSL (`enable f16;`), Float16 with 16-bit storage in SPIR-V,
  `half` with shader model 6.2 in HLSL (`dxc -HV 2018 -enable-16bit-types`). On the CPU it is a `float` (f64) rounded to the
  nearest f16 (ties to even) after each operation, as the GPU rounds. A float literal next to an f16 is one; `f16(x)`,
  `float(h)`, `int(h)` convert; f16 and f32 do not mix without a conversion (FDG0006). In buffers, uniforms and
  `[f16]` arrays they are stored as 16 bits.
  GLSL ES has no f16: there an f16 is a highp float (not mediump, so results stay those of the other targets), and
  an f16 in a uniform or storage buffer is FDG0023. `rgba16float` images and `@format` also store f16.

## Functions

Lane by lane, for floats: `sin cos tan asin acos atan atan2 sinh cosh tanh exp exp2 log log2 pow sqrt
inversesqrt floor ceil fract round trunc radians degrees saturate step mix smoothstep fma`.
Also for int and u32: `abs sign min max clamp`. A scalar argument is spread over the lanes: `clamp(v, 0.0, 1.0)`,
`mix(a, b, 0.5)`, `step(0.5, v)`. Geometry: `dot length distance normalize cross reflect refract faceforward`.
Matrices: `transpose determinant`. `select(if_false, if_true, cond)`. Conversions: `int(x)`, `float(x)`, `u32(x)`.
On the GPU `pow(x, y)` with x below 0 is undefined, as in WGSL (MSL uses `powr`).

Textures: `sample(t, s, uv)` (uv from 0 to 1; the mip level: see below; `sample(t, s, uv, ivec2(dx, dy))` moves uv by a constant
offset in texels, literals from -8 to 7), `load(t, ivec2)` (a pixel; outside is undefined on the GPU,
the edge pixel on the CPU), `store(img, ivec2, vec4)`, `size(t)` as an ivec2. `sample_level(t, s, uv, level)` reads a
mip level (a float; between two levels it mixes them); `sample(cube, s, dir)` and `sample_level(cube, s, dir, level)`
read a texturecube in the direction `dir`. `gather(t, s, uv, c)` gives lane `c` (a literal 0 to 3) of the 4 pixels a
linear sample at uv would mix, in the order of WGSL's textureGather. On the CPU,
`texture2d(w, h, rgba)` makes a texture from 4 floats per pixel, row by row, `texturecube(size, levels, rgba)` a cube
(for each level the faces +x, -x, +y, -y, +z, -z), `image2d(w, h)` an image of zeros, `sampler(true)` a linear and
`sampler(false)` a nearest sampler; they clamp to the edge, `sampler(linear, true)` repeats the texture.
`texture2d(w, h, levels, rgba)` has mip levels, one after the other, each half the size (EXPERIMENTAL). The CPU does not
filter across the edges of the faces of a cube; the GPU does, and weighs pixels and levels with fewer bits.

Mip levels (EXPERIMENTAL). In a fragment shader, and the functions it calls, `sample` takes the level from how far uv moves to
the neighbouring pixels, as `texture()` in GLSL, `.Sample` in HLSL and `.sample` in Metal do. In the other stages, which
have no neighbours, it reads level 0; on the CPU too. `sample_level` gives the level in any stage;
`sample_grad(t, s, uv, dx, dy)` takes it from the gradients dx and dy of uv, in any stage (not for cubes);
`sample_bias(t, s, uv, b)` adds b to the automatic level, in a fragment shader only. With a texture2d_array the layer comes after
uv. `sample_compare` and `gather` read level 0.

Every pixel of a 2 x 2 block must reach `sample`, `sample_bias`, `dpdx`, `dpdy` and `fwidth`: in an `if` or a loop that depends on
the pixel, or after an early `return` that does, they are an error (FDG0013), by the uniformity rule of WGSL, on all targets.
Take the sample or the derivative before it, or use `sample_level` or `sample_grad`. A condition on a uniform is fine.

More textures: `sample(arr, s, uv, layer)`, `sample_level(arr, s, uv, layer, level)`, `load(arr, ivec2, layer)`,
`layers(arr)` for a texture2d_array (layer an int; on the CPU it clamps); `sample(t3, s, uvw)`, `load(t3, ivec3)`,
`size(t3)` (an ivec3) for a texture3d, trilinear on the CPU. `sample_compare(d, sc, uv, ref)` (also
`sample_compare(darr, sc, uv, layer, ref)`) gives 1.0 where `ref <= depth` (less-equal), and with a linear
`sampler_cmp(true)` mixes the four results as percentage-closer filtering; `load(d, ivec2)` reads a depth.
On the CPU `texture2d_array(w, h, n, rgba)`, `texture3d(w, h, d, rgba)`, `depth2d(w, h, depths)`,
`depth2d_array(w, h, n, depths)` make them, layer by layer, one float per pixel for depths.

Images: `image2d` is rgba32float; a parameter `@format(f) img: image2d` gives another storage format, one of
`rgba32float rgba16float rgba8unorm rgba8snorm r32float rg32float r32uint r32sint rgba32uint rgba32sint`.
`store` writes a vec4 (an integer format takes an ivec4 or uvec4), and on the CPU rounds it as the format
keeps it (f16 to even, unorm8, snorm8; missing lanes read as 0, 0, 1). `load(img, ivec2)` reads it back; an entry
point that loads and stores one image binds it read_write (Metal: needs read-write texture tier 2 for 8- and
16-bit formats).

Atomics, on an item of a `[int]` or `[u32]` buffer or of a `@workgroup` array: `atomic_add(xs[i], v)`,
`atomic_sub`, `atomic_min`, `atomic_max`, `atomic_and`, `atomic_or`, `atomic_xor` give the new value, as the
atomics of threads do; `atomic_exchange(xs[i], v)` the old value; `atomic_get(xs[i])`, `atomic_set(xs[i], v)`;
`atomic_cas(xs[i], old, new)` is true if it swapped (weak on the GPU: it may fail spuriously, so loop). An item
that an atomic touches is atomic in every access of that entry point. On the CPU an invocation runs alone and
the same names work on the item.

Fragment shaders: `discard()` drops the fragment (a statement; on the CPU the function returns zeros);
`dpdx(x)`, `dpdy(x)`, `fwidth(x)` and their `_fine` and `_coarse` forms are the derivatives across the pixels of
a quad (0 on the CPU, where a fragment runs alone).

Indirect arguments: a compute shader fills a `[dispatch_args]` (x, y, z), `[draw_args]` (vertex_count,
instance_count, first_vertex, first_instance) or `[draw_indexed_args]` (index_count, instance_count, first_index,
base_vertex, first_instance) buffer; the host passes it to dispatchThreadgroups(indirectBuffer:),
vkCmdDispatchIndirect, DispatchIndirect or glDispatchComputeIndirect (all u32 except base_vertex, an int).

Bits: `bitcast_float(x)`, `bitcast_u32(x)`, `bitcast_int(x)` read the 32 bits of x as another type;
`count_ones`, `count_leading_zeros`, `count_trailing_zeros`, `reverse_bits` of an int or u32. GLSL ES 3.00 has none of
these four: the compiler writes `fledge_bitCount` and so on into the text.

`array(N, x)` in GPU code, with a literal N, is an array of N items of one invocation, each set to x
(`var part = array(16, u32(0))`); it stays in its function. x is a number, a vector or a `value struct`.

`const DISK = [vec2(0.0, 1.0), vec2(0.5, 0.25)]` outside functions is a table of constants (EXPERIMENTAL): numbers of 32
bits, bool, vectors or matrices. A shader reads `DISK[i]`, i of any kind, and `len(DISK)`; code of the CPU reads it too. Its floats have 32 bits.
`const KEYS: [u32] = [1, 2]` gives the type. The GPU does not check i, as for a buffer. Each target has a constant array,
`constant float2 DISK[2]` in MSL, so nothing is bound.

## Workgroups and subgroups

A parameter `@workgroup(n) tile: [T]` of a compute shader is an array of n items shared by the invocations of a
workgroup; `barrier()` waits until every invocation of the workgroup gets there and sees what the others wrote to
it, `storage_barrier()` the same for buffers. A subgroup is the invocations that the GPU runs in lockstep (32 on
Apple GPUs): `@builtin(subgroup_invocation_id)`, `@builtin(subgroup_size)`, and `subgroup_add`,
`subgroup_inclusive_add`, `subgroup_exclusive_add`, `subgroup_min`, `subgroup_max` of a value of every
invocation, `subgroup_shuffle(x, lane)` and `subgroup_broadcast(x, lane)` (x of that lane). Only MSL has
`subgroup_invocation_id` in a workgroup of two or three dimensions; write `@compute(64)` for the others. On the CPU an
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
- `[T]`: a storage buffer. It is read-only if neither the entry point nor its helpers write to it.
  Pass a storage, workgroup or uniform array to a helper by name, as in `sum(xs, n)` for
  `fn sum(a: [float], n: int) -> float`. The helper may pass it on. The binding stays with the entry point.
  A uniform stays read-only. Helpers cannot return a buffer or take a local array, texture table or mesh output.
- textures, images and samplers; `@format(f)` before an image2d gives its storage format.
- `@uniform(n) lights: [Light]`: a uniform buffer of exactly n items, read-only (EXPERIMENTAL). An item is a multiple of 16
  bytes: vec4, ivec4, uvec4, mat3, mat4, or a struct, whose error adds the padding (FDG0014). At most 65536 bytes; WebGL2
  and Vulkan promise only 16384. On the CPU the call stops if the array does not have n items.
- Anything else: a uniform buffer (a struct, vector, matrix or number).

An index outside a buffer, a uniform array or a `@workgroup` array stops the program on the CPU and is undefined on the GPU:
Fledge adds no clamping on any target (a browser clamps the WGSL itself).

Bindings follow the parameter order: in WGSL, SPIR-V and HLSL every resource counts (`@group(0) @binding(i)`,
descriptor set 0); in Metal buffers, textures and samplers count apart (`[[buffer(i)]]`, `[[texture(i)]]`, `[[sampler(i)]]`).
`@slot(n)` before such a parameter gives it the number n, from 0 to 255, in every target (EXPERIMENTAL):
`@slot(8) frame: Frame` is `[[buffer(8)]]`, `@binding(8)` and register b8. The others keep the number of their place. Two
buffers, two textures or two samplers cannot have one number (FDG0015); a buffer and a texture can, but not in WGSL,
SPIR-V and HLSL for DXC. Not for a table of textures; Direct3D 9 ignores it for uniforms.
A vertex shader returns a vec4, the position, or a struct with `@builtin(position) pos: vec4` and `@location(n)`
fields; a fragment shader a vec4 (color 0) or a struct of `@location(n)` fields, and maybe `@builtin(frag_depth) depth: float`,
the depth from 0 to 1 that the depth test uses (EXPERIMENTAL). A compute shader returns nothing.

```
struct VOut {
	@builtin(position) pos: vec4
	@location(0) uv: vec2
}

@vertex
fn vs(@builtin(vertex_index) i: int) -> VOut {
	let uv = vec2(float((i<<1)&2), float(i&2))
	return VOut { pos: vec4(uv*2.0-1.0, 0.0, 1.0), uv: uv }
}

@fragment
fn fs(v: VOut, tex: texture2d, smp: sampler) -> vec4 {
	return sample(tex, smp, v.uv)
}
```

### What a host binds

`fledge shader FILE --target T --resources` (EXPERIMENTAL) writes, instead of the code, its entry points and their resources
as JSON, in the order of the parameters; `resources` of `fledge_shader_options` does it inside a game:

```json
{"ok":true,"entries":[{"name":"fs","stage":"fragment","resources":[
{"name":"frame","kind":"uniform","size":32,"number":8,"code":"frame"},
{"name":"color","kind":"texture","number":0,"code":"color"}]}]}
```

- `kind`: `uniform`, `storage`, `texture`, `table`, `image`, `sampler`, `acceleration_structure` or `draw_commands`.
- `access` of a storage buffer (`read`, `read_write`) and of an image (`write`, `read_write`); `size` of a uniform in bytes.
- `number`: the binding, or the index in Metal; `register` in HLSL, `b8`. A sampler of the HLSL for DXC has none: its number
  is a place in the heap of samplers. `"group":1` for a table of textures.
- `code`: its name in the text: in GLSL ES that of the uniform block, of the buffer block or of the sampler variable.
- In GLSL ES and Direct3D 9 a texture has the name of its `sampler`, which is not in the list itself, and a resource that
  the shader does not use is left out.
- `workgroup` of a compute or mesh shader: its three sizes.

## Ray queries

Inline ray tracing in any shader: Metal (`metal::raytracing`, `intersection_query`), SPIR-V (SPV_KHR_ray_query)
and HLSL (DXR 1.1 `RayQuery`, shader model 6.5). WGSL (WebGPU) and GLSL ES have none: FDG0023.
An `acceleration_structure` parameter of an entry point is a resource (Metal: an instance acceleration structure
at a buffer index; the others: binding i). `var q = ray_query(scene, origin, dir, tmin, tmax, flags, mask)` starts
a query (flags as Vulkan's: 1 opaque, 2 not opaque, 4 accept the first hit, 16 and 32 cull back and front faces);
`ray_proceed(q)` steps it and is true while a candidate waits; `ray_candidate(q)` and `ray_committed(q)` give a
`ray_hit { kind, t, instance_custom_index, instance_index, geometry_index, primitive_index, barycentrics,
front_face }` (kind 0 none, 1 triangle, 2 generated, 3 box); `ray_confirm(q)` commits the candidate and
`ray_terminate(q)` ends the query. A ray_query is a local of one function. On the CPU
`acceleration_structure(vertices: [vec3])` makes a scene of triangles of 3 vertices each, and a query walks them in
order (a triangle is front-facing when its vertices go clockwise as seen from the origin with x right, y up and
z forward: the left-handed view of Metal and DXR).

## Mesh shaders

`@mesh(x, y, z)` like `@compute`, for Metal (`[[mesh]]`), SPIR-V (SPV_EXT_mesh_shader, SPIR-V 1.4) and HLSL
(shader model 6.5); WGSL and GLSL ES have none: FDG0023. It takes the compute builtins, resources, and two
outputs: `@vertices(N) verts: [V]`, V a struct like the output of a vertex shader, and `@triangles(N) tris: [uvec3]`.
It writes whole items, `verts[i] = v` and `tris[i] = uvec3(a, b, c)`, never reads them, and calls
`mesh_counts(vertices, triangles)` once. The fragment shader takes V. On the CPU the outputs are plain arrays.
There are no object (task, amplification) shaders yet.

## Tables of textures (EXPERIMENTAL)

`textures: [texture2d; N]` in an entry point is a table of N textures, N up to 4096 and a number or a constant of the file. They
may differ in size and mip levels. `textures[i]` stands only as the first argument of a texture function, as
`sample(textures[m.albedo], s, uv)`, `load` or `size`: keep the index, not the texture. `len(textures)` is N.

- i may differ from one pixel or invocation to the next. Where Fledge cannot see that it does not, HLSL gets
  `NonUniformResourceIndex` and SPIR-V `NonUniform`; Metal needs no mark.
- An index past the end or below 0 reads the last texture on every GPU (`min(uint(i), N-1)`), never a foreign descriptor. On
  the CPU it stops the program (FDG1001).
- The host puts a texture in every slot: one that is empty is undefined on every GPU. Put a 1 x 1 texture into unused slots.
- Metal: an argument buffer, `array<texture2d<float>, N>`, at the next `[[buffer]]` index; write each texture's `gpuResourceID` (8
  bytes) and call `useResource`. Vulkan: set 1, one binding with N descriptors. D3D12: N registers in space1. The binding in set 1 and the first register of a table
  are the sum of the lengths of the tables before it. WGSL and GLSL ES have no such tables (FDG0023): use a `texture2d_array`.
- On the CPU it is an array of exactly N textures.

Not every GPU has them, and one that has not may give no error: ask it before you make the pipeline, as `texture_table` in
examples/metal/gpu.fdg does.

| | What the GPU must have | Ask |
|---|---|---|
| Metal | argument buffers of tier 2, macOS 13 or iOS 16; on tier 1 a table filled with IDs reads 0 | `argumentBuffersSupport` of the MTLDevice is 1 (`MTLArgumentBuffersTier2`) |
| Vulkan | descriptor indexing (1.2, or VK_EXT_descriptor_indexing) | features `shaderSampledImageArrayDynamicIndexing` and `shaderSampledImageArrayNonUniformIndexing`; turn both on. N within `maxPerStageDescriptorSampledImages` |
| D3D12 | resource binding tier 1 up to 128 textures in a stage, tier 2 for more; shader model 6.0 | `ResourceBindingTier` of D3D12_FEATURE_D3D12_OPTIONS |

Apple silicon Macs have tier 2 (seen on an M3); the virtual GPU of Intel Macs on GitHub's CI has tier 1.

## Addresses of buffers (EXPERIMENTAL)

A `buffer_address` is the 64-bit address of a buffer, 8 bytes in a struct or a `[buffer_address]`. A shader reads what is there by
index, so one dispatch reaches the vertices of every mesh of a scene without binding each:

```
struct Mesh {
	vertices: buffer_address
	indices: buffer_address
}

@compute(64)
fn pull(@builtin(global_invocation_id) id: uvec3, meshes: [Mesh], out: [float]) {
	let m = meshes[0]
	if is_null(m.vertices) {
		return
	}
	out[int(id.x)] = load_float(m.vertices, load_u32(m.indices, id.x)*3)
}
```

- `load_u32(a, i)` and `load_float(a, i)` read the 4 bytes at item i, an int or u32, of one address as the shader likes. There is no
  way to write through an address, or to compute with one. `is_null(a)` is true for 0.
- The GPU does not check i, as for any storage buffer, nor that the address is one. On the CPU an address is an array,
  `buffer_address(xs)` of a `[u32]` or `[float]`, and an index outside stops the program (FDG1001); `buffer_address()` is null.
- Metal: a `ulong`; write `gpuAddress` of the MTLBuffer (macOS 13, iOS 16) and call `useResource`. The GPU must have
  argument buffers of tier 2: on tier 1, as the virtual GPU of Intel Macs in CI has, a read gives rubbish. Vulkan: SPIR-V with
  SPV_KHR_physical_storage_buffer; write what `vkGetBufferDeviceAddress` gives, turn on the feature `bufferDeviceAddress` (1.2),
  and align it to 4. HLSL, WGSL and GLSL ES have no addresses: `load_u32` and `load_float` are FDG0023 there.

## Draws encoded on the GPU (EXPERIMENTAL)

A compute shader with a parameter `commands: draw_commands` writes the commands of a Metal indirect command buffer: draws of indexed
triangles, each with its own buffers. Only Metal has them (FDG0023 elsewhere). tests/shaders/encodedraws.fdg is a whole example.

- `reset_draw(commands, i)` empties command i; a command keeps what an earlier dispatch wrote.
- `set_vertex_buffer(commands, i, buffer, offset, slot)` and `set_fragment_buffer(...)` give the draw a storage buffer of the entry
  point, `offset` bytes from its start, at `[[buffer(slot)]]`.
- `draw_indexed(commands, i, indices, index_count, instance_count, first_index, base_vertex, first_instance)` with `indices` a `[u32]`.
- i, offsets, slots and counts are int or u32. The GPU checks none of them: compare with the sizes first.
- The host makes the MTLIndirectCommandBuffer, puts it at `[[id(0)]]` of the argument buffer at the next `[[buffer]]` index (an
  MTLArgumentEncoder of the function), calls `useResource` for it and the buffers, and draws with `executeCommandsInBuffer`.
  The GPU must be of the family Mac2 or Apple4 (`supportsFamily:`).
- On the CPU `draw_commands(n)` notes what is encoded, for tests: `commands.draws[i]` is a draw_indexed_args, and
  `commands.vertex_offsets[i*31+slot]` and `fragment_offsets` the offsets, -1 where there is no buffer. A draw past the end of
  `indices` stops the program.

## How the EXPERIMENTAL parts were checked

| | MSL | SPIR-V | HLSL | WGSL | GLSL ES |
|---|---|---|---|---|---|
| `f16` | run on an Apple M3, equal to the CPU | spirv-val, not run | run on WARP, equal to the CPU | naga, not run | glslang, not run |
| ray queries | run on an Apple M3, equal to the CPU | spirv-val, not run | run on WARP, equal to the CPU | FDG0023 | FDG0023 |
| mesh shaders | run on an Apple M3, equal to the CPU | spirv-val, not run | run on WARP, equal to the CPU | FDG0023 | FDG0023 |
| `@uniform(n)`, `[T; N]` | run on an Apple M3, equal to the CPU | spirv-val, not run | run on WARP, equal to the CPU | naga, not run | run as WebGL2 |
| mip levels, bias, gradients | run on an Apple M3, equal to the CPU | spirv-val, not run | DXC, not run | naga, not run | run as WebGL2 |
| tables of textures | run on an Apple M3, equal to the CPU | spirv-val, not run | DXC, not run | FDG0023 | FDG0023 |
| buffer addresses | run on an Apple M3 Ultra, equal to the CPU | run on lavapipe, equal to the CPU | FDG0023 | FDG0023 | FDG0023 |
| tables of constants | compiled by the host compiler only | run on lavapipe, equal to the CPU | DXC, not run | naga, not run | glslang, not run |
| encoded draws | run on an Apple M3 Ultra, equal to the CPU | FDG0023 | FDG0023 | FDG0023 | FDG0023 |
| `hlsl50` | | | run on Direct3D 11 (Windows on ARM64, CI), equal to the CPU | | |
| `hlsl30` | | | two samples run on Direct3D 9 (Windows on ARM64, CI), equal to the CPU | | |
| `frag_depth` | run on an Apple M3, equal to the CPU | spirv-val, not run | DXC, not run | naga, not run | run as WebGL2 |

`--target hlsl` is for DXC: shader model 6.0, or 6.2 with f16 and 6.5 with ray queries and mesh shaders. For FXC
(`D3DCompile`) there are hlsl50 and hlsl30, below.
Its language is HLSL 2018, where a bool vector may be the condition of `?:`, so `-HV 2018` is needed. The first lines of the
text give the options for each entry point, `// main: dxc -HV 2018 -T cs_6_0 -E main`; one with the name of an HLSL
intrinsic (`lit`) gets a `_`. The right side of `&&` and `||` still runs only when it decides. tests/shaders/dxc.sh compiles
the HLSL with DXC on Windows.

## Direct3D 11 and Direct3D 9

EXPERIMENTAL. Both are compiled with FXC, `D3DCompile` of d3dcompiler_47.dll. The first lines of the text name the
profile of each entry point and its registers: `// ps_main: fxc /T ps_3_0 /E ps_main`, `// ps_main: ps_main_u is c0 to c10`.

`--target hlsl50`, Direct3D 11:

- `@location(n)` of a vertex attribute and of what goes to the fragment shader has the semantic `TEXCOORDn`.
- Direct3D 11 and 12 (`hlsl` too) match the two stages by registers. A fragment shader may take only some of the values if
  its vertex or mesh shader is in the same file: the text has the others as well. Otherwise give both the same struct.
- Registers count for each letter in the order of the parameters: uniforms b0, b1; textures and buffers that are only
  read t0, t1; samplers s0; written buffers and images u0. Buffers are raw (ByteAddressBuffer).
- Vertex and fragment shaders with uniforms and textures compile with the profiles vs_4_0 and ps_4_0 too.
- A store into a buffer that does not come after the earlier ones in memory is in a `[loop]` of one round: FXC joins stores
  and would lose some (tests/shaders/stores.fdg). To write a whole struct once is the shortest.
- FDG0023: ray queries, mesh shaders, tables of textures, 64-bit integers, subgroups, buffer addresses. An f16 is a
  float, and cannot be in a buffer.

`--target hlsl30`, Direct3D 9, shader model 3.0: vertex and fragment shaders with uniforms and textures.

- Attributes and what goes to the fragment shader have the semantic `TEXCOORDn`, colors `COLORn`.
- Uniforms are the registers from c0 on, one after the other, 16 bytes each, with the bytes that the other targets have:
  `SetVertexShaderConstantF(0, bytes, registers)`, and `SetPixelShaderConstantF` for the fragment shader. A vertex shader
  has room for 255 of them, a fragment shader for 224.
- A texture and the sampler that reads it are one there, sN for the N-th texture. One texture with two samplers is FDG0023.
- Direct3D 9 has the centers of the pixels half a pixel from where the others have them. Set c255 of the vertex shader to
  (-1/width, 1/height, 0, 0) of the target, and the image is the same; without it nothing moves.
- Integers are floats: exact up to 16777216, and they do not wrap. Compile without D3DCOMPILE_ENABLE_STRICTNESS.
- A loop whose turns FXC cannot count when it compiles ends after 255 turns, as the hardware does.
- `break`, `continue` and a `return` in a loop are flags in the text, as FXC gets some of them wrong for shader model 3.0.
- FDG0023: storage buffers, compute shaders, `vertex_index` and `instance_index`, integers in uniforms, operators on bits,
  `load`, `size` and `gather`, depth textures and arrays of textures, z and w of the `position` of a fragment.

tests/shaders/fxc.sh compiles the samples with FXC on Windows and draws with both APIs; the images equal those of the CPU.

## What GPU code cannot do

Functions that run on the GPU are the entry points and all functions they call. They cannot use `str`, maps,
arrays other than the buffers of entry points and `array(N, x)`, `T?`, `T!`, enums, `match`, `if let`,
inline functions, `for x in items`, `assert`, `print` or other built-ins with effects, `extern fn`, or recursion
(FDG0013). Parameters, also their fields, are read-only there (FDG0007). An int wraps on the GPU but stops the
program on the CPU (FDG1017); a u32 wraps on both, and `int(x)` of a u32 keeps its bits; `round` of a half rounds away from zero on the CPU and in MSL, to even in WGSL.

Not every target has pointers in buffers or draws encoded on the GPU ("Addresses of buffers" and "Draws encoded on the GPU"
above). Two ways to write them work on all targets:

- For pointers: put what they point to into one buffer of `[u32]` and keep offsets, `words[mesh.vertices+i*mesh.stride]`, with
  `bitcast_float` for floats (tests/shaders/bigbuffer.fdg). The host puts the data into one buffer; a device limits how large a
  binding is (Vulkan promises 128 MB).
- For encoded draws: a compute shader writes `[draw_indexed_args]`, with an instance_count of 0 for a draw that must not run
  (tests/shaders/culldraws.fdg). Only the arguments come from the GPU: a draw finds its own data with first_instance, and Metal has
  no call that runs many such draws, so there the CPU still encodes one call for each.

## Buffer layout

A struct in a buffer must have the same layout on every target, so that the CPU writes it once (FDG0014):
each field starts at a multiple of its alignment, counted from the sizes before it, and the size of the struct
is a multiple of its largest alignment (16 for a struct inside another one).

| Type | Size | Alignment |
|---|---|---|
| `float`, `int`, `u32` | 4 | 4 |
| `long`, `u64`, `buffer_address` | 8 | 8 |
| `vec2`, `ivec2`, `uvec2` | 8 | 8 |
| `vec3`, `ivec3`, `uvec3` | 12 | 16 |
| `vec4`, `ivec4`, `uvec4` | 16 | 16 |
| `mat3`, `mat4` | 48, 64 | 16 |
| `f16`, `half2` | 2, 4 | 2, 4 |
| `half3`, `half4` | 6, 8 | 8 |
| a struct | its size | 16 |

`bool` and `mat2` cannot be in a buffer. The error's fix adds padding fields `_pad0: float`, ... where they are
needed: `{ a: float, v: vec3 }` becomes `{ a: float, _pad0: float, _pad1: float, _pad2: float, v: vec3 }`.
In MSL a vec3 field of such a struct is a `packed_float3` (a half3 a `packed_half3`, an ivec3 a `packed_int3`), so all targets agree.
A gap of 2 bytes gets `_padN: f16`.

An array in a struct has a fixed length (EXPERIMENTAL), N a number or a constant of the file:

```
struct Frame {
	planes: [vec4; 6]
	bones: [mat4; 64]
	info: ivec4
}
```

- In a struct of a uniform buffer an item is a multiple of 16 bytes: a vec4, ivec4, uvec4, mat3, mat4 or a struct. So
  `[float; 8]` is written `[vec4; 2]`. In a struct used only in storage buffers `[int; 3]` and `[vec2; 4]` work too; a
  vec3 item does not. No arrays of arrays. What follows the array starts right after it on every target.
- On the CPU the field is an ordinary array, `Frame { planes: array(6, vec4(0.0)), ... }`. A call of the entry point stops if
  it does not have N items (in a storage buffer it looks at the first struct only).
- In GPU code such a struct stays in its parameter: use `f.bones[i]` and `len(f.planes)`, pass items to functions. It cannot be
  a local, an argument or a result. `[T; N]` stands nowhere else but in tables of textures (below): not in a struct that no shader reads.

## GLSL ES and WebGL2

`--target glsl` writes GLSL ES 3.00 (WebGL2, OpenGL ES 3.0) for an entry point that fits it, else 3.10 (compute
shaders, storage buffers in fragment shaders, images); `--target webgl2` asks for 3.00 and `gles310` for 3.10.
GLSL has one entry point per text: `--entry NAME` picks it, and without it the texts of all follow each other,
each starting with its `#version` line and a line `// fledge entry NAME STAGE VERSION es`. Lines after them name the bindings:
`// texture binding B (tex) + sampler binding S (smp): _group_0_binding_B_fs` is the combined sampler2D of a
texture and a sampler (GLSL has no separate samplers), `// buffer binding B (p): NAME_block_0Fragment` a uniform or
storage block. It is translated from the WGSL by naga, with wgpu's conventions: clip space y up and z from 0 to 1
as in the other targets (gl_Position is flipped and remapped), so row 0 of a framebuffer is the top of the
image and derivatives have the same sign everywhere. GLSL ES cannot load from a depth texture (if the
shader only loads, declare it `texture2d` and take `.x`: valid on every target), nor have 64-bit
integers (an error says so); WGSL has no 64-bit integers either.

The OpenGL ES of the Android emulator (API 30, seen in our CI) ignores sampler objects and reads a DEPTH_COMPONENT32F
texture wrongly: set the filters on the texture, and use DEPTH_COMPONENT24 for a shadow map.

## One scene on every API

tests/scene.sh draws one scene with Metal, Vulkan, Direct3D 12, WebGL2, WebGPU and OpenGL ES, from the same shaders
(tests/scene/shaders.fdg), and compares the pictures. Its host programs show how to bind what `fledge shader` writes:
depth, mip levels, a shadow map, instances, blending, a pass into an HDR target; d3d12.fdg has the sampler heap of naga.

## Together with hand-written MSL

A program may keep some shaders in Metal's language beside those of Fledge, such as one that encodes draws on the GPU
(tests/shaders/handmsl shows both ways below, and runs them):

- Compile each text to a library of its own. A pipeline may take its vertex function from one and its fragment function from
  the other; they can also use the same buffers one after the other. Fledge code cannot call an MSL function, nor contain MSL.
- Names: an entry point, a struct and its fields keep their names; one that MSL reserves gets a `_` (`kernel_`),
  a function with the name of a struct a `_fn`. Where files have a name in common, as `main.fdg` and `tint.fdg` a `go`,
  entry points and functions of other files get their file's name before it (`tint_go`), structs a number (`S1_Params`).
- Operators of your structs work in shaders, also those of another file. In the target `fn -(a: Fixed, b: Fixed)` is `op_sub`
  and `fn -(a: Fixed)` is `op_neg`.
  In a single library the two texts must not define the same name twice.
- Indices: in the order of the parameters, counted from 0 for buffers (also uniforms), textures and samplers apart,
  and anew for each entry point. `@builtin` and `@location` parameters and `@workgroup` arrays take none of these.
- Structs in buffers: "Buffer layout" above, with the fields in the same order. A `vec3` field is a `packed_float3`, an
  `ivec3` a `packed_int3`, but an item of a `[vec3]` a `float3` (16 bytes); the others are `float2`, `float4`, `int`, `uint`, `long`, `float4x4` and so on.
- From the vertex to the fragment shader: `@location(n)` is `[[user(locnN)]]`, with the number for N (`[[user(locn0)]]`), and
  `@builtin(position)` is `[[position]]`.
- The workgroup size is not in the MSL code but in the comment above a kernel, `// workgroup size 64 1 1`: the host passes it.

## Errors

FDG0013 code that cannot run on the GPU, in a function that runs there. FDG0014 a struct of a buffer whose layout
would differ between targets. FDG0015 a wrong attribute, entry point, builtin or location. FDG0023 `fledge shader`
for a target that lacks a feature the shaders use (ray queries, mesh shaders, 64-bit integers, f16 buffers). Only MSL takes
a constant without a finite value, as `1.0/0.0` or `sqrt(-1.0)`: elsewhere it is FDG0023.

SPIR-V, HLSL and GLSL ES come from the WGSL through naga (the translator of wgpu), which also validates it.

Benchmarks against hand-written MSL, WGSL, GLSL and HLSL: bench/shaders/README.md.
