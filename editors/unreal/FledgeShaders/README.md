# Fledge Shaders for Unreal Editor 5

This experimental source plugin adds **Tools → Generate Fledge Compute Shader...** to the Level Editor.
It turns one Fledge compute entry into a UE shader source file. Generation runs on demand and blocks the editor
until the compiler exits. The plugin does not schedule GPU work or add a runtime module to your game.

## Install

1. Close the editor. Copy this entire `FledgeShaders` folder into a writable C++ project's `Plugins` folder.
   The descriptor should be at `MyProject/Plugins/FledgeShaders/FledgeShaders.uplugin`.
2. Build or obtain a trusted Fledge executable with HLSL support. Set `FLEDGE_BIN` to its **absolute path**
   in the environment of the editor. On Windows choose `fledge.exe`. A GUI launcher may need to be restarted
   to inherit changes to the environment.
3. Regenerate project files, build the project's Editor target with the UE5 toolchain, enable **Fledge Shaders**
   under **Edit → Plugins**, and restart the editor. No prebuilt plugin binaries are included.

For example, on macOS you can launch an installed editor from a terminal with the variable already set.

```sh
export FLEDGE_BIN="/absolute/path/to/fledge"
"/path/to/UE_5.x/Engine/Binaries/Mac/UnrealEditor.app/Contents/MacOS/UnrealEditor" "/path/to/MyProject.uproject"
```

## Generate a compute shader

1. Choose **Tools → Generate Fledge Compute Shader...** and select `editors/shaders/scale.fdg` from the Fledge repository.
2. Enter `scale`. Choose **Review generation** and verify the compiler, source and destination shown in the confirmation.
   Select **Yes** to run Fledge. No compiler runs when the plugin loads or when you open a project.
3. Inspect `Plugins/FledgeShaders/Shaders/Private/Fledge_scale.usf`. Use the virtual path
   `/FledgeShaders/Private/Fledge_scale.usf` and entry `scale`. Regenerate after editing the Fledge file.
   The output name depends on the entry alone. Two sources with the same entry target the same file.
   Keep hand-written shader changes in a separate file.

The editor launches the configured executable directly, with arguments equivalent to the following command.

```text
fledge shader "/path/to/scale.fdg" --target hlsl --entry scale -o "/path/to/temporary-file.tmp"
```

Use a trusted compiler and source. The dialog does not search the project or PATH for an executable.
An entry must be an ASCII identifier of 1–128 characters. The HLSL backend can emit the entire module
even for an unknown entry, so the plugin checks the DXC stage, exact entry name, function and thread declaration
before publishing the file. A CLI failure, wrong entry, wrong stage or multiple entries leave the previous
shader untouched. The generated source includes `FledgePlatform.ush` before the Fledge HLSL.

## Use the output

The early editor module maps `/FledgeShaders` to this plugin's `Shaders` directory during `PostConfigInit`.
The generated file is source for a global shader. Register your own `FGlobalShader` subclass in an editor
module loaded at `PostConfigInit`, with `RenderCore` and `RHI` as dependencies. Generate the file first, then
rebuild and restart the editor. For a class named `FFledgeScaleCS` the registration is

```cpp
IMPLEMENT_GLOBAL_SHADER(FFledgeScaleCS, "/FledgeShaders/Private/Fledge_scale.usf", "scale", SF_Compute);
```

The example uses `RWByteAddressBuffer scale_values`, bound at `u0`, and a thread group of `(4, 1, 1)`.
Bind a writable raw buffer with four 32-bit floats and dispatch one group. For input `[1, 2, 3, 4]` the expected
output is `[2, 4, 6, 8]`. Fledge emits HLSL for DXC. UE platform-specific compiler options and resource
bindings still need to be verified for the target RHI. To package a shader in a game, put the source,
its includes and mapping in a runtime module that participates in cooking. This editor-only mapping
will be unavailable in the packaged game.

## Check the plugin

From the repository root, run the source-layout and CLI checks with a compiler you trust.

```sh
python3 editors/unreal/FledgeShaders/Tests/check.py --fledge "/absolute/path/to/fledge"
```

The check runs the example's CPU test, exercises paths with spaces, generates HLSL for two distinct names and
checks the thread count, buffer operations and rejection cases. Pass `--source /path/to/scale.fdg` if you copied
the plugin outside the repository. This test is independent of the UE toolchain.

In an Unreal Editor development build, run `Automation RunTests Fledge.Shaders.ComputeInput` from the editor
console to test the actual plugin's argument and HLSL checks. For an end-to-end check, generate the sample,
retry with `missing` and confirm the original file is unchanged, then register and dispatch the shader as above.
The final editor build and GPU dispatch require a local UE5 installation.

For runtime compilation on macOS, see the [standalone Metal example](Examples/Mac).
It uses a worker with a private command queue and sends one float buffer back to the CPU.
This example does not change the editor plugin or the Unreal renderer.
