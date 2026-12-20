using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using System;
using System.IO;
using UnityEditor.Build.Reporting;

public static class BuildBench
{
    public static void Build()
    {
        var scene = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
        new GameObject("Shader benchmark").AddComponent<ShaderBench>();
        EditorSceneManager.SaveScene(scene, "Assets/Bench.unity");
        var standard = Shader.Find("Standard");
        if (standard == null) throw new Exception("Missing built-in Standard shader");
        if (!AssetDatabase.LoadAssetAtPath<Material>("Assets/Resources/Stock.mat"))
            AssetDatabase.CreateAsset(new Material(standard), "Assets/Resources/Stock.mat");
        PlayerSettings.colorSpace = ColorSpace.Linear;
        if (File.Exists("Assets/Resources/GammaUnity.shader"))
        foreach (var name in new[] { "Gamma", "Sharp", "Color" })
            foreach (var suffix in new[] { "Unity", "Fledge" })
            {
                var shader = AssetDatabase.LoadAssetAtPath<Shader>("Assets/Resources/" + name + suffix + ".shader");
                if (!shader || ShaderUtil.ShaderHasError(shader)) throw new Exception("Invalid shader " + name + suffix);
            }
        PlayerSettings.SetArchitecture(BuildTargetGroup.Standalone, 1);
        PlayerSettings.fullScreenMode = FullScreenMode.Windowed;
        PlayerSettings.runInBackground = true;
        PlayerSettings.SetUseDefaultGraphicsAPIs(BuildTarget.StandaloneOSX, false);
        PlayerSettings.SetGraphicsAPIs(BuildTarget.StandaloneOSX, new[] { UnityEngine.Rendering.GraphicsDeviceType.Metal });
        var report = BuildPipeline.BuildPlayer(new BuildPlayerOptions {
            scenes = new[] { "Assets/Bench.unity" }, target = BuildTarget.StandaloneOSX,
            locationPathName = Path.GetFullPath("Output/Bench.app"),
            options = BuildOptions.Development
        });
        if (report.summary.result != BuildResult.Succeeded) throw new Exception("Player build failed");
        Debug.Log("PLAYER_BUILD_OK");
    }
}
