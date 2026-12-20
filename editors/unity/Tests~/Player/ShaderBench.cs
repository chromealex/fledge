using UnityEngine;
using Unity.Profiling;
using Unity.Profiling.LowLevel.Unsafe;
using System;
using System.IO;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using Fledge.Shaders;
using Clock = System.Diagnostics.Stopwatch;

// Development Player. Measure GPU program creation separately from a full draw with readback.
public class ShaderBench : MonoBehaviour
{
    Texture2D input, read;
    RenderTexture rt;
    const int N = 256;
    string folder;
    int round;
    Dictionary<string, ProfilerRecorder> markers = new Dictionary<string, ProfilerRecorder>();

    static double Now() => 1000.0 * Clock.GetTimestamp() / Clock.Frequency;
    void Start()
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        folder = Environment.GetEnvironmentVariable("BENCH_DIR");
        round = int.Parse(Environment.GetEnvironmentVariable("BENCH_ROUND"));
        Application.runInBackground = true;
        QualitySettings.vSyncCount = 0;
        Debug.Log($"DEVICE {Application.unityVersion} {SystemInfo.graphicsDeviceType} {SystemInfo.graphicsDeviceName}");
        StartCoroutine(Guard(Run()));
    }
    IEnumerator Guard(IEnumerator run)
    {
        while (true)
        {
            try { if (!run.MoveNext()) break; }
            catch (Exception e) { foreach (var recorder in markers.Values) recorder.Dispose(); Debug.LogException(e); Application.Quit(1); yield break; }
            yield return run.Current;
        }
        foreach (var recorder in markers.Values) recorder.Dispose();
        Debug.Log("PLAYER_BENCH_OK");
        Application.Quit(0);
    }
    Camera view;
    MeshRenderer sphere;
    void InitScene()
    {
        RenderSettings.ambientMode = UnityEngine.Rendering.AmbientMode.Flat;
        RenderSettings.ambientLight = Color.black;
        RenderSettings.ambientIntensity = 0;
        RenderSettings.reflectionIntensity = 0;
        RenderSettings.skybox = null;
        RenderSettings.fog = false;
        QualitySettings.antiAliasing = 0;
        QualitySettings.shadows = ShadowQuality.Disable;
        QualitySettings.pixelLightCount = 1;
        view = new GameObject("View").AddComponent<Camera>();
        view.enabled = false;
        view.renderingPath = RenderingPath.Forward;
        view.allowHDR = false;
        view.allowMSAA = false;
        view.useOcclusionCulling = false;
        view.clearFlags = CameraClearFlags.SolidColor;
        view.backgroundColor = Color.black;
        view.transform.position = new Vector3(0, 0, -1.6f);
        view.fieldOfView = 42;
        view.targetTexture = rt;
        var sun = new GameObject("Sun").AddComponent<Light>();
        sun.type = LightType.Directional;
        sun.shadows = LightShadows.None;
        sun.transform.rotation = Quaternion.Euler(25, -25, 0);
        sun.intensity = 0.8f;
        sun.color = Color.white;
        RenderSettings.sun = sun;
        var obj = new GameObject("Sphere");
        obj.AddComponent<MeshFilter>().sharedMesh = Resources.GetBuiltinResource<Mesh>("Sphere.fbx");
        var radius = obj.GetComponent<MeshFilter>().sharedMesh.bounds.extents.x;
        view.aspect = 1;
        view.transform.position = new Vector3(0, 0, -3.2f * radius);
        sphere = obj.AddComponent<MeshRenderer>();
        sphere.lightProbeUsage = UnityEngine.Rendering.LightProbeUsage.Off;
        sphere.reflectionProbeUsage = UnityEngine.Rendering.ReflectionProbeUsage.Off;
        sphere.receiveShadows = false;
        sphere.shadowCastingMode = UnityEngine.Rendering.ShadowCastingMode.Off;
        sphere.enabled = false;
        view.Render();
    }
    void Draw(Material material)
    {
        if (sphere.enabled) view.Render();
        else if (material == null) Graphics.Blit(input, rt);
        else Graphics.Blit(input, rt, material, 0);
        var old = RenderTexture.active;
        RenderTexture.active = rt;
        read.ReadPixels(new Rect(0, 0, N, N), 0, 0, false);
        RenderTexture.active = old;
    }
    void AddMarkers()
    {
        var handles = new List<ProfilerRecorderHandle>();
        ProfilerRecorderHandle.GetAvailable(handles);
        foreach (var h in handles)
        {
            var d = ProfilerRecorderHandle.GetDescription(h);
            var n = d.Name;
            if (n.IndexOf("Shader", StringComparison.OrdinalIgnoreCase) < 0 &&
                n.IndexOf("Pipeline", StringComparison.OrdinalIgnoreCase) < 0 &&
                n.IndexOf("Program", StringComparison.OrdinalIgnoreCase) < 0) continue;
            if (!markers.ContainsKey(n) && d.UnitType.ToString() == "TimeNanoseconds")
            {
                var r = ProfilerRecorder.StartNew(d.Category, n, 128,
                    ProfilerRecorderOptions.StartImmediately | ProfilerRecorderOptions.SumAllSamplesInFrame | ProfilerRecorderOptions.WrapAroundWhenCapacityReached);
                if (r.Valid) markers.Add(n, r);
            }
        }
        Debug.Log("MARKERS " + string.Join("|", markers.Keys));
    }
    void ResetMarkers() { foreach (var recorder in markers.Values) { recorder.Reset(); recorder.Start(); } }
    void LogMarkers(string label)
    {
        foreach (var pair in markers)
        {
            long sum = 0, count = 0;
            foreach (var sample in pair.Value.ToArray()) { sum += sample.Value; count += sample.Count; }
            if (sum > 0) Debug.Log($"MARK {label} {pair.Key} {sum} {count}");
        }
    }
    IEnumerator Run()
    {
        input = new Texture2D(N, N, TextureFormat.RGBA32, false, true);
        input.wrapMode = TextureWrapMode.Clamp;
        input.filterMode = FilterMode.Bilinear;
        var pixels = new Color32[N * N];
        for (int i = 0; i < pixels.Length; ++i)
            pixels[i] = new Color32((byte)(i % N), (byte)(i / N), (byte)((i / N + i % N) / 2), 255);
        input.SetPixels32(pixels);
        input.Apply();
        read = new Texture2D(N, N, TextureFormat.RGBA32, false, true);
        rt = new RenderTexture(N, N, 24, RenderTextureFormat.ARGB32, RenderTextureReadWrite.Linear);
        rt.Create();
        InitScene();
        for (int i = 0; i < 6; i++) { Draw(null); yield return null; }
        AddMarkers();
        yield return null;
        string[] names = Resources.Load<Shader>("GammaUnity") == null ?
            new[] { "Standard" } : new[] { "Standard", "Gamma", "Sharp", "Color" };
        for (int slot = 0; slot < names.Length; ++slot)
        {
            string name = names[(slot + round) % names.Length];
            Color32[] reference = null;
            for (int side = 0; side < 2; ++side)
            {
                string key = name + ((side + round) % 2 == 0 ? "Unity" : "Fledge");
                var shader = key == "StandardUnity" ? Resources.Load<Material>("Stock").shader : Resources.Load<Shader>(key);
                if (shader == null || !shader.isSupported) throw new Exception("Unsupported " + key);
                var m = new Material(shader);
                sphere.enabled = name == "Standard";
                if (sphere.enabled)
                {
                    m.SetTexture("_MainTex", input);
                    m.SetColor("_Color", Color.white);
                    m.SetFloat("_Metallic", 0.35f);
                    m.SetFloat("_Glossiness", 0.45f);
                    sphere.sharedMaterial = m;
                    Debug.Log($"SHADER {key} {shader.name} {QualitySettings.activeColorSpace} {shader.GetPropertyFlags(shader.FindPropertyIndex("_Metallic"))}");
                }
                if (name == "Gamma") m.SetFloat("_Gamma", 1.5f);
                if (name == "Sharp") { m.SetFloat("_Size", 0.0007f); m.SetFloat("_Inten", 1.5f); }
                if (name == "Color")
                {
                    Matrix4x4 mat = Matrix4x4.zero;
                    mat.m01 = mat.m12 = mat.m20 = mat.m33 = 1;
                    m.SetMatrix("_colorTransform", mat);
                }
                yield return null;
                yield return null;
                ResetMarkers();
                string label = "Bench.First." + key;
                double start = Now();
                UnityEngine.Profiling.Profiler.BeginSample(label);
                Draw(m);
                UnityEngine.Profiling.Profiler.EndSample();
                double first = Now() - start;
                yield return null;
                yield return null;
                yield return null;
                LogMarkers(key);
                var result = read.GetPixels32();
                if (sphere.enabled)
                {
                    byte[] image = new byte[result.Length * 4];
                    Buffer.BlockCopy(Array.ConvertAll(result, c => (int)c.r | c.g << 8 | c.b << 16 | c.a << 24),
                        0, image, 0, image.Length);
                    File.WriteAllBytes(Path.Combine(folder, round + "-" + key + ".rgba"), image);
                }
                int diff = 0, nonflat = 0, altered = 0;
                for (int i = 0; i < result.Length; ++i)
                {
                    Color32 a = result[i], b = reference == null ? result[i] : reference[i];
                    if (!a.Equals(result[0])) nonflat++;
                    if (!a.Equals(pixels[i])) altered++;
                    diff = Math.Max(diff, Math.Max(Math.Abs(a.a - b.a), Math.Max(Math.Abs(a.r - b.r),
                           Math.Max(Math.Abs(a.g - b.g), Math.Abs(a.b - b.b)))));
                }
                if (reference == null) reference = result;
                if (nonflat < N || altered < N || diff > 2)
                    throw new Exception($"Invalid image {key} max={diff} nonflat={nonflat} altered={altered}");
                double[] times = new double[9];
                ResetMarkers();
                for (int i = 0; i < times.Length; ++i)
                {
                    start = Now();
                    Draw(m);
                    times[i] = Now() - start;
                    yield return null;
                }
                yield return null;
                LogMarkers(key + "_warm");
                Array.Sort(times);
                Debug.Log($"DRAW {key} {first:F6} {times[4]:F6} {diff} {nonflat} {altered}");
                sphere.enabled = false;
                Destroy(m);
            }
        }
        string code = Resources.Load<TextAsset>("scale").text;
        float[] data = { 1, 2, 3, 4 };
        var cache = Path.Combine(folder, "archive");
        Directory.CreateDirectory(cache);
        double t = Now();
        using (var ticket = FledgeMetal.Preload(code, "scale", cache))
        {
            double submit = Now() - t;
            FledgeMetal.Preparation state;
            string error;
            while ((state = ticket.Poll(out error)) == FledgeMetal.Preparation.Pending)
            {
                if (Now() - t > 30000) throw new Exception("Timeout");
                yield return null;
            }
            if (state == FledgeMetal.Preparation.Failed) throw new Exception(error);
            double available = Now() - t;
            double start = Now();
            if (!ticket.TryExecute(data, 4)) throw new Exception("GPU failure");
            double run = Now() - start;
            for (int i = 0; i < 4; i++) if (data[i] != (i + 1) * 2) throw new Exception("Wrong GPU answer");
            Debug.Log($"TICKET {state} {submit:F6} {available:F6} {run:F6}");
        }
        FledgeMetal.Drain();
        RenderTexture.active = null;
        view.targetTexture = null;
        rt.Release();
    }
}
