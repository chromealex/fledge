using System;
using System.IO;
using Fledge.Shaders.Editor;
using UnityEditor;
using UnityEngine;

public static class FledgeSmoke
{
    public static void Run()
    {
        var compiler = Environment.GetEnvironmentVariable("FLEDGE_BIN");
        string input = Path.Combine(Application.dataPath, "Test Folder/scale.fdg");
        string path = FledgeCompute.Build(compiler, input, "scale");
        string first = File.ReadAllText(path);
        if (!first.Contains("#pragma kernel scale") || !first.Contains("scale_values")) throw new Exception("Kernel or buffer missing");
        FledgeCompute.Build(compiler, input, "scale");
        try { FledgeCompute.Build(compiler, input, "absent"); throw new Exception("Accepted a missing kernel"); }
        catch (InvalidOperationException) {}
        catch (InvalidDataException) {}
        if (File.ReadAllText(path) != first) throw new Exception("Changed an existing asset");
        var shader = AssetDatabase.LoadAssetAtPath<ComputeShader>(path);
        if (!shader) throw new Exception("ComputeShader import failed");
        Debug.Log("FLEDGE_IMPORT_OK");
        if (!SystemInfo.supportsComputeShaders) { Debug.Log("FLEDGE_GPU_SKIPPED"); return; }
        int kernel = shader.FindKernel("scale");
        float[] data = { 1, 2, 3, 4 };
        using (var buffer = new ComputeBuffer(4, sizeof(float), ComputeBufferType.Raw))
        {
            buffer.SetData(data);
            shader.SetBuffer(kernel, "scale_values", buffer);
            shader.Dispatch(kernel, 1, 1, 1);
            buffer.GetData(data);
        }
        for (int i = 0; i < 4; i++) if (data[i] != 2 * (i + 1)) throw new Exception("Wrong GPU value");
        Debug.Log("FLEDGE_GPU_OK");
#if UNITY_EDITOR_OSX
        if (!string.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLEDGE_METAL")))
        {
            using (var runtime = new Fledge.Shaders.FledgeMetal())
            {
                string source = File.ReadAllText(input);
                for (int pass = 0; pass < 3; pass++)
                {
                    if (pass == 2) source = source.Replace("*= 2.0", "*= 3.0");
                    var output = runtime.RunAsync(source, "scale", new float[] { 1, 2, 3, 4 }, 4).GetAwaiter().GetResult();
                    if (output.Reused != (pass == 1)) throw new Exception("Wrong cache state");
                    for (int i = 0; i < 4; i++)
                        if (output.Values[i] != (pass == 2 ? 3 : 2) * (i + 1)) throw new Exception("Wrong runtime result");
                }
            }
            Debug.Log("FLEDGE_RUNTIME_OK");
        }
#endif
    }
}
