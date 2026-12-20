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
