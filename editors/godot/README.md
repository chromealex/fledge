# Fledge compute shaders for Godot 4

Build a Fledge compute function as a Godot `.glsl` resource. The editor runs
Fledge and SPIRV-Cross locally. The game loads the imported shader through
[RenderingDevice](https://docs.godotengine.org/en/stable/classes/class_renderingdevice.html).
The game does not need the compiler or the add-on.

## Install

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

From the repository root, run `python3 editors/godot/tests/check.py` with
`fledge`, `spirv-cross`, `spirv-val` and `glslangValidator` installed. It builds
the sample in a directory with spaces and validates both SPIR-V modules.
Set `GODOT_BIN` to a Godot editor executable and pass `--require-godot` to
require the temporary project and GDScript checks as well. They cover invalid
entries, truncated or malformed input, missing tools, repeated builds and
preserving existing files. The headless test does not dispatch GPU work.
