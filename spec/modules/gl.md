# gl: OpenGL ES 3.2 and OpenGL 3.3

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

The OpenGL C API, generated from the registry gl.xml (tools/glgen.py): every command of OpenGL ES 2.0–3.2, those of
OpenGL 3.3 that ES lacks (`gl.clear_depth`, `gl.get_buffer_sub_data`, `gl.polygon_mode`, `gl.query_counter` ...), and the
constants of both. The library of the driver is opened at run time; nothing to link. Not in `--interpret`, and not for
programs in `wasm32`: a page uses `webgl`, which has the same names. A library may have it: the C of
`fledge build --lib static --target wasm32-emscripten` (spec/interop.md) compiles with Emscripten, where the commands of ES 3.0 are
those of WebGL 2, and the later ones do nothing.

Names: `glBufferData` is `gl.buffer_data`, `glTexImage2D` is `gl.tex_image_2d`, `GL_ARRAY_BUFFER` is `gl.ARRAY_BUFFER`.

| Call | Result |
|---|---|
| `load()` | finds the commands for the context that is current on this thread; false without OpenGL |
| `offscreen()` | makes an ES 3 context without a window through EGL (Linux, Android) and loads; false elsewhere |
| `begin_thread()`, `end_thread()` | an ES 3 context of its own for a task, beside the one of the main thread, and its end (Linux, Android; false elsewhere): programs built there come back with `get_program_binary` |
| `loaded("glDispatchCompute")` | whether the library has the command; ask `get_string(gl.VERSION)` what the context can |
| `load_as(name, other)` | takes the command from an extension: `load_as("glTexBuffer", "glTexBufferEXT")` |
| `integer(name)`, `number(name)` | one value of `get_integerv`, `get_floatv` |
| `create_buffer()`, `delete_buffer(b)` ... | one object instead of `gen_buffers(n, out)`; also texture, framebuffer, renderbuffer, vertex_array, sampler, query |
| `shader_source(s, text)`, `shader_value(s, name)`, `shader_info_log(s)` | the source; one value of `get_shaderiv`; its messages. Also `program_value`, `program_info_log` |
| `null()`, `is_null(p)`, `offset(p, n)`, `alloc(n)`, `free_mem(p)` | for `ptr`; zeroed memory of C |
| `u64_at(p, i)`, `u32_at`, `f32_at`, `ptr_at`, `set_u64_at(p, i, v)`, `copy_mem(to, from, n)`, `same_mem(a, b, n)` | memory that C gave, such as a mapped buffer; `ptr_at` reads an address from 8 bytes, also on 32-bit systems |

- Enums, names of objects and sizes are `int` (an unsigned number above 2^31 is negative: `gl.INVALID_INDEX` is -1),
  byte sizes and offsets `long`, booleans `bool`, `GLsync` and mapped memory `ptr`.
- Arrays of numbers are `[int]`, `[long]`, `[f32]`; booleans in memory `[u8]`. C reads or writes the items in place: give
  an array that is long enough.
- Data is a `ptr`; the variants `_u8`, `_f32`, `_int` take an array: `gl.buffer_data_f32(target, size, data, usage)`, the
  size in bytes. `gl.null()` only makes room.
- `indices`, `pointer` and `indirect` are places in the bound buffer, a `long`.

```
use gl
fn main() {
	if !gl.offscreen() { return }
	print(gl.get_string(gl.VERSION))
	let buffer = gl.create_buffer()
	let data: [f32] = [0.0, 0.5, -0.5, -0.5, 0.5, -0.5]
	gl.bind_buffer(gl.ARRAY_BUFFER, buffer)
	gl.buffer_data_f32(gl.ARRAY_BUFFER, len(data)*4, data, gl.STATIC_DRAW)
	gl.delete_buffer(buffer)
}
```

A program: tests/gl/triangle.fdg. The commands are one table for the whole program (on Windows one for each thread, as
the driver asks): call `load` after the context is current. Undefined: calls without a current context, wrong pointers
and arrays that are too short.
