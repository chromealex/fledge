# Unity Standard timing on macOS

This test compares the built-in Standard shader with a direct-lighting Fledge port.
It covers opaque metallic shading with one texture, one directional light, smoothness,
a diffuse lobe, a GGX specular lobe and Fresnel. Both use a sphere and a 256 × 256
linear render target in the built-in forward renderer. Metallic uses the same Gamma
property flag on both materials. Probes, ambient light, fog and shadows are off.
The port does not implement other passes, lightmaps, transparency or additional maps.

[metallic.fdg](metallic.fdg) implements the fragment shading. [standard.py](standard.py)
calls Fledge, translates the resource bindings and adds a Unity vertex shader and
ShaderLab pass. Both assets go through Unity's build pipeline before the Player starts.
This measures how much work Unity still does at first use. Neither path compiles
source text at that moment. The separate compute test uses the [native bridge](../../../metal).

## Run

From the repository root with Unity 6 and Mac build support installed, run

```sh
export UNITY_EDITOR=/Applications/Unity/Hub/Editor/6000.0.71f1/Unity.app/Contents/MacOS/Unity
cargo build --release
bash editors/metal/build.sh
bash editors/unity/Tests~/Player/build.sh
BENCH_TRACE=1 bash editors/unity/Tests~/Player/run.sh 20
```

Pass the printed results directory to `python3 editors/unity/Tests~/Player/results.py`.
Use a fresh output directory for each build configuration. The project lives in
`target/metal/player`. Optional local pairs in `EFFECTS` must be Gamma, Sharp and
Color with Unity and Fledge suffixes and a .shader extension. All six are required
for the optional blit tests. They are not distributed with this benchmark.

## Read the measurements

The harness alternates which shader draws first across fresh Player processes.
It checks that the image is nonuniform and changed, then compares every RGBA
byte in the two renders. An error over 2 levels fails the run. The two Standard
framebuffers are saved in raw RGBA8 format. Keep the system driver cache intact.
The first launch after a driver or shader change may take much longer.

- `Shader.CreateGPUProgram` is Unity's CPU time for GPU program creation in the first draw window.
- `GpuProgramMetal.GetCachedPipeline` includes the Metal pipeline lookup. It can hit the system cache.
- First draw includes rendering and synchronous readback. Warm draw is the median of nine repeats.
- These intervals can overlap. Do not add them. The .raw files contain the full Unity profiles.
- TICKET reports a separate four-float compute check. Its availability time includes waiting until the next frame.

The test logs may contain local paths. Keep local measurements out of the public leaderboard.
