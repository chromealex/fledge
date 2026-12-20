# Fledge compute shaders for Godot 4

Run Fledge compute code in a Godot game with [RenderingDevice](https://docs.godotengine.org/en/stable/classes/class_renderingdevice.html).
The game library consumes SPIR-V directly. The optional editor plugin produces an imported
`.glsl` resource. Both paths need Godot 4.3 or later with Forward+ or Mobile.

## Compile and dispatch in a game

Copy [runtime.gd](addons/fledge_shaders/runtime.gd) and [spirv.gd](addons/fledge_shaders/spirv.gd)
to `res://addons/fledge_shaders/`. These two files work independently of the editor plugin.
The runtime does not use SPIRV-Cross or GLSL.

For a shipping game, build [scale.fdg](../shaders/scale.fdg) before export. From the project
directory, with the source in `shaders/`, run

```sh
fledge shader shaders/scale.fdg --target spirv --entry scale --entry-main -o shaders/scale.spv
```

Include `*.spv` in the export preset's non-resource file filter. This path needs no compiler
in the game. The module must contain one compute entry named `main`. Use trusted bytecode.
The loader checks the header, instruction boundaries and entry. Run `spirv-val` during builds
for complete SPIR-V validation.

Attach [examples/scale.gd](examples/scale.gd) to a Node. It loads the bytes and dispatches
one workgroup twice on independent input buffers. Both readbacks must contain
`[2.0, 4.0, 6.0, 8.0]`. The second dispatch reuses the same pipeline.

```gdscript
const Compute = preload("res://addons/fledge_shaders/runtime.gd")

func run_scale() -> void:
    var runtime := Compute.new()
    var binary := FileAccess.get_file_as_bytes("res://shaders/scale.spv")
    var values := PackedFloat32Array([1.0, 2.0, 3.0, 4.0])
    var result := runtime.dispatch_f32(binary, values, Vector3i.ONE)
    if result.error.is_empty():
        print(result.values)
    else:
        push_error(result.error)
    runtime.close()
```

For **runtime compilation on desktop**, set `FLEDGE_BIN` to an absolute path to the
trusted compiler executable before launching the game. Enable `compile_source` on the example
Node. It calls `start_compile(path, entry)`, checks `compile_ready()` on each frame and
takes `finish_compile().spirv` after checking the returned error. Each instance accepts one
job at a time. The compiler runs on a worker via [OS.execute](https://docs.godotengine.org/en/stable/classes/class_os.html#class-os-method-execute)
with a separate argument vector. Paths with spaces work. The source and its imports must be
real files visible to the compiler, for example in `user://`. A packed `res://` file is
inaccessible to an external process. Never compile player-supplied code.

### Device and lifetime

- Call the library from one thread. Only source compilation runs on a worker. The first
  `prepare(bytes)` creates an [RDShaderSPIRV](https://docs.godotengine.org/en/stable/classes/class_rdshaderspirv.html)
  and its shader and compute pipeline on a local device. Each instance caches successful
  preparations by comparing the full bytes against private copies. After a successful reload,
  call `release(old_bytes)` to retire the previous version once its GPU work has finished.
- `dispatch_f32` expects one writable float32 storage buffer at set 0, binding 0.
  Its last argument counts workgroups. Choose dimensions and bounds for your kernel.
  This helper waits for the GPU and releases its bindings and buffer after every readback.
- For custom bindings, `prepare` returns borrowed `shader` and `pipeline` RIDs and a
  `cached` flag. Use `device()` for those RIDs. Check `result.error` before using any
  result. Finish custom work and free your own bindings and buffers before closing.
  `close()` joins any compiler worker, frees cached pipelines and shaders, then releases
  the local device. A running compiler can delay shutdown.

## Install the editor plugin

1. Use a Godot 4.3 or later project with **Forward+** or **Mobile**. The
   Compatibility renderer does not support compute shaders.
2. Copy [addons/fledge_shaders](addons/fledge_shaders) to
   `res://addons/fledge_shaders/`. Check that `plugin.cfg` is directly inside it.
3. Put `fledge` and `spirv-cross` on the editor's PATH, or set `FLEDGE_BIN` and
   `SPIRV_CROSS_BIN` to absolute executable paths before starting Godot.
   Use trusted executables. Each variable names one program without flags or quotes.
4. Open **Project → Project Settings → Plugins** and enable **Fledge Shaders**.

For example, launch an editor from a terminal on macOS or Linux with

```sh
export FLEDGE_BIN=/absolute/path/to/fledge
export SPIRV_CROSS_BIN=/absolute/path/to/spirv-cross
godot --editor --path /absolute/path/to/project
```

On Windows use the paths to the two `.exe` files in the same environment variables.

## Build the sample

Copy [scale.fdg](../shaders/scale.fdg) to `res://shaders/scale.fdg`.
Open **Project → Tools → Build Fledge Compute Shader…**. Select the file,
enter `scale` and click **Build**. The status box reports the output or tool
diagnostics. Wait for Godot to import `res://shaders/scale.scale.glsl`.

The command runs synchronously on request. Rebuild after source changes.
The add-on runs the following tools with separate arguments through
[OS.execute](https://docs.godotengine.org/en/stable/classes/class_os.html#class-os-method-execute).
It checks the compute entry in the SPIR-V module before conversion.

```sh
fledge shader scale.fdg --target spirv --entry scale -o module.spv
spirv-cross module.spv --vulkan-semantics --version 450 --stage comp --entry scale --output shader.comp
```

The add-on checks the GLSL with a local RenderingDevice. For headless validation
set `GLSLANG_VALIDATOR_BIN` to the path of `glslangValidator`. It then runs
`glslangValidator -V -S comp` instead. Neither check guarantees that a shader
will run on every target GPU.

The output starts with `#[compute]` and `#version 450`. The add-on stages
the complete file beside the source after validation and preserves the previous
version during replacement. It refuses to overwrite an unmarked file. Keep hand
edits in a different file. Rebuilding replaces files with the generated header.

## Run one workgroup

Attach this script to a Node. The sample uses set 0, binding 0, with four
32-bit floats in one storage buffer. The `@compute(4)` entry runs four invocations
when the dispatch requests one workgroup.

```gdscript
extends Node

func _ready() -> void:
    var rd := RenderingServer.create_local_rendering_device()
    if rd == null:
        push_error("A local RenderingDevice is required")
        return
    var file := load("res://shaders/scale.scale.glsl") as RDShaderFile
    var shader := rd.shader_create_from_spirv(file.get_spirv())
    var data := PackedFloat32Array([1.0, 2.0, 3.0, 4.0]).to_byte_array()
    var buffer := rd.storage_buffer_create(data.size(), data)
    var slot := RDUniform.new()
    slot.uniform_type = RenderingDevice.UNIFORM_TYPE_STORAGE_BUFFER
    slot.binding = 0
    slot.add_id(buffer)
    var bindings := rd.uniform_set_create([slot], shader, 0)
    var pipeline := rd.compute_pipeline_create(shader)
    var commands := rd.compute_list_begin()
    rd.compute_list_bind_compute_pipeline(commands, pipeline)
    rd.compute_list_bind_uniform_set(commands, bindings, 0)
    rd.compute_list_dispatch(commands, 1, 1, 1)
    rd.compute_list_end()
    rd.submit()
    rd.sync()
    var values := rd.buffer_get_data(buffer).to_float32_array()
    print(values) # [2.0, 4.0, 6.0, 8.0]
    rd.free_rid(pipeline)
    rd.free_rid(bindings)
    rd.free_rid(buffer)
    rd.free_rid(shader)
    rd.free()
```

This example waits for the GPU to make the result easy to check. See Godot's
[compute shader guide](https://docs.godotengine.org/en/stable/tutorials/shaders/compute_shaders.html)
for dispatch and synchronization.

## Test

For the direct game path, set `FLEDGE_BIN` to an absolute compiler path and run
`python3 editors/godot/tests/runtime.py`. This uses `spirv-val` and `spirv-dis` to verify one
compute entry named `main` and checks rejection of an unknown entry. With `GODOT_BIN` set,
`--require-godot` tests the background worker and error handling in a temporary project.
Use `--gpu` on a machine with a display and compute support to require a real dispatch,
readback from both the prebuilt and background-compiled modules, and exact cache reuse.

For the editor path, run `python3 editors/godot/tests/check.py` with
`fledge`, `spirv-cross`, `spirv-val` and `glslangValidator` installed. It builds
the sample in a directory with spaces and validates both SPIR-V modules.
Set `GODOT_BIN` to a Godot editor executable and pass `--require-godot` to
require the temporary project and GDScript checks as well. They cover invalid
entries, truncated or malformed input, missing tools, repeated builds and
preserving existing files. The headless test does not dispatch GPU work.
