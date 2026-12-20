using System;
using System.IO;
using Fledge.Shaders.Editor;
using UnityEditor;
using UnityEngine;
#if UNITY_EDITOR_OSX
using FledgeMetal = Fledge.Shaders.FledgeMetal;
#endif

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
            TestPreload(File.ReadAllText(input));
            Debug.Log("FLEDGE_RUNTIME_OK");
        }
#endif
    }

#if UNITY_EDITOR_OSX
    // Batch test only. A game polls once per frame instead of blocking here.
    static void WaitFor(FledgeMetal.Ticket ticket, FledgeMetal.Preparation expected)
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        while (true)
        {
            var state = ticket.Poll(out string error);
            if (state != FledgeMetal.Preparation.Pending)
            {
                if (state != expected)
                    throw new Exception($"Expected {expected}, got {state}. {error}");
                if ((state == FledgeMetal.Preparation.Failed) != (error.Length > 0))
                    throw new Exception("Wrong Metal preload diagnostic");
                return;
            }
            if (clock.Elapsed.TotalSeconds > 60) throw new TimeoutException("Metal preload timed out");
            System.Threading.Thread.Sleep(5);
        }
    }

    static void Verify(FledgeMetal.Ticket ticket, int factor)
    {
        float[] input = { 1, 2, 3, 4 };
        var result = ticket.ExecuteAsync(input, 4).GetAwaiter().GetResult();
        for (int i = 0; i < input.Length; i++)
            if (input[i] != i + 1 || result[i] != factor * (i + 1))
                throw new Exception("Wrong Metal preload dispatch or modified async input");
    }

    static void TestPreload(string source)
    {
        // Keep the test archive in the disposable Unity project, outside Assets.
        string cache = Path.Combine(Path.GetDirectoryName(Application.dataPath),
            "Metal Cache " + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(cache);
        string other = source.Replace("*= 2.0", "*= 3.0");
        if (other == source) throw new Exception("Missing variant in test kernel");
        try
        {
            try
            {
                using (FledgeMetal.Preload(source, "scale", "relative"))
                    throw new Exception("Accepted a relative Metal cache path");
            }
            catch (ArgumentException) {}

            using (var twice = FledgeMetal.Preload(source, "scale", cache))
            using (var triple = FledgeMetal.Preload(other, "scale", cache))
            {
                WaitFor(twice, FledgeMetal.Preparation.Compiled);
                WaitFor(triple, FledgeMetal.Preparation.Compiled);
                Verify(twice, 2);
                Verify(triple, 3);
                using (var broken = FledgeMetal.Preload(source, "missing"))
                {
                    WaitFor(broken, FledgeMetal.Preparation.Failed);
                    if (broken.TryExecute(new float[] { 1, 2, 3, 4 }, 4))
                        throw new Exception("Ran a failed Metal ticket");
                }
                Verify(twice, 2);
            }
            FledgeMetal.Drain();
            if (Directory.GetFiles(cache, "*", SearchOption.AllDirectories).Length == 0)
                throw new Exception("Missing Metal archive");
            using (var restored = FledgeMetal.Preload(source, "scale", cache))
            {
                WaitFor(restored, FledgeMetal.Preparation.ArchiveHit);
                Verify(restored, 2);
            }
            using (var fresh = FledgeMetal.Preload(source, "scale", ""))
            {
                WaitFor(fresh, FledgeMetal.Preparation.Compiled);
                Verify(fresh, 2);
            }
            var abandoned = FledgeMetal.Preload(other, "scale");
            abandoned.Dispose();
            abandoned.Dispose();
            try
            {
                abandoned.Poll(out _);
                throw new Exception("Polled a disposed Metal ticket");
            }
            catch (ObjectDisposedException) {}
        }
        finally
        {
            FledgeMetal.Drain();
        }
        Debug.Log("FLEDGE_METAL_PRELOAD_ARCHIVE_OK");
    }
#endif
}
