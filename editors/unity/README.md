# Fledge compute shaders for Unity 6

This experimental editor package turns one Fledge compute entry into a Unity
`.compute` asset. The game uses the generated asset without the compiler.

1. In Package Manager, choose **Install package from disk** and open this
   folder's `package.json`. Copy [scale.fdg](../shaders/scale.fdg) into Assets.
2. Open **Tools → Fledge → Build Compute Shader...**. Choose a trusted local
   Fledge executable (or set `FLEDGE_BIN` before starting Unity), the source
   under Assets and the entry `scale`.
3. Click **Build compute shader**. Assign `scale.scale.fledge.compute` to a
   ComputeShader field. Rebuild after edits, including edits to dependencies.

For the sample, pass the shader to this method from a Unity script.

```csharp
static void Run(UnityEngine.ComputeShader shader)
{
    int kernel = shader.FindKernel("scale");
    float[] data = { 1, 2, 3, 4 };
    using (var buffer = new UnityEngine.ComputeBuffer(4, sizeof(float), UnityEngine.ComputeBufferType.Raw))
    {
        buffer.SetData(data);
        shader.SetBuffer(kernel, "scale_values", buffer);
        shader.Dispatch(kernel, 1, 1, 1);
        buffer.GetData(data);
    }
    UnityEngine.Debug.Log(string.Join(", ", data)); // 2, 4, 6, 8
}
```

The example binds a raw buffer by its HLSL name. Check resource names and
thread group dimensions in the generated file for other entries. This package
handles compute kernels only. It does not create Shader Graph nodes or materials.
Compiler errors leave the last generated asset in place. Unity reports target
platform errors in the Console. See the [Unity compute shader manual](https://docs.unity3d.com/6000.0/Documentation/Manual/class-ComputeShader.html).

## Smoke test

Set `UNITY_EDITOR` and `FLEDGE_BIN` to absolute executable paths and run
`bash editors/unity/Tests~/smoke.sh`. The test prints its temporary project path.
It checks import, regeneration and a missing kernel. When compute is available
it dispatches the shader and verifies all four results.

## Runtime compilation on a Mac

Build the [Metal bridge](../metal) and put `libFledgeMetal.dylib` in `Assets/Plugins` for macOS.
The package includes the C# wrapper in Runtime. Use only a trusted, self-contained kernel.
An async method in the game can pass the text of `scale.fdg` directly.

```csharp
using (var kernel = new Fledge.Shaders.FledgeMetal())
{
    var data = new float[] { 1, 2, 3, 4 };
    var first = await kernel.RunAsync(source, "scale", data, 4);
    var again = await kernel.RunAsync(source, "scale", data, 4);
    UnityEngine.Debug.Log(again.Reused); // True
}
```

Keep one instance across edits and await each operation before disposing it.
This runs on a separate Metal queue with CPU readback. It does not create a Unity ComputeShader asset.
To test both paths, set `FLEDGE_METAL` to the absolute path of the library before running the smoke test.

### Preload variants and keep a disk cache

With the ticket API in `libFledgeMetal.dylib`, start preparing each known variant
during loading. Keep its ticket for as many dispatches as needed. Each ticket has
its own pipeline, so switching variants does not evict another one. The original
`RunAsync` example above remains available.

This method belongs in a Unity script on macOS. Call it from the Unity thread
with the trusted text of `scale.fdg`. The async loop yields to Unity while
the native queue compiles the kernel. The second call can load the same
variant from disk after the first ticket has been disposed.

```csharp
using System;
using System.IO;
using System.Threading.Tasks;
using Fledge.Shaders;
using UnityEngine;

public static class ScaleExample
{
    public static async Task<float[]> Run(string source)
    {
        string cache = Path.Combine(Application.persistentDataPath, "FledgeMetal");
        Directory.CreateDirectory(cache);
        using (var ticket = FledgeMetal.Preload(source, "scale", cache))
        {
            while (true)
            {
                var state = ticket.Poll(out string error);
                if (state == FledgeMetal.Preparation.Failed)
                    throw new InvalidOperationException(error);
                if (state != FledgeMetal.Preparation.Pending)
                {
                    Debug.Log(state); // Compiled or ArchiveHit
                    break;
                }
                await Task.Yield();
            }
            return await ticket.ExecuteAsync(new float[] { 1, 2, 3, 4 }, 4);
        }
    }
}
```

- Pass an absolute path to a trusted directory. Omit it or use `null` or
  `""` to disable the disk cache. `ArchiveHit` reports a native archive hit
  for a newly prepared ticket. The existing `RunAsync` property `Result.Reused`
  reports reuse within that instance.
- `Poll` reports preparation status without waiting for compilation.
  Use `ExecuteAsync` after `Compiled` or `ArchiveHit`. It copies the input and
  waits for GPU readback on a worker. `TryExecute` updates the array in place
  and waits for readback on the caller's thread. It returns false for a pending
  or failed ticket or a dispatch error.
- Keep one operation at a time per ticket. You can dispose a ticket during
  preparation. Await outstanding dispatches before disposing their tickets.
  At shutdown, dispose all tickets and call `FledgeMetal.Drain()` before
  unloading the library. Draining waits for native work and can block a frame.

The macOS smoke test with `FLEDGE_METAL` requires a GPU that supports Metal
archives. It checks two variants, repeated execution, a failed entry, disk reuse,
disabled caching and release during preparation. Look for
`FLEDGE_METAL_PRELOAD_ARCHIVE_OK` in the Unity editor log.
