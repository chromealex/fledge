# Real shaders: well-known open-source shaders against their Fledge ports

The five shaders of [bench/shaders](../README.md) were written for the benchmark. The 14 here come from
projects people use: a Vulkan sample collection, the glTF reference renderer, AMD FidelityFX, the Bevy engine
and a GPU prefix-sum library. Each was ported to Fledge by hand, using the same algorithm in the style Fledge
code is normally written. Each port runs on Metal on the same inputs as its original.

| shader | what it stresses | from | licence |
|---|---|---|---|
| `deferred` | lighting of a G-buffer by 6 point lights, a loop over a light buffer | Sascha Willems, Vulkan, `deferred/deferred.frag` (GLSL, HLSL) | MIT |
| `ssao` | 64 samples of a hemisphere per pixel, a projection per sample, a repeating noise texture | Sascha Willems, `ssao/ssao.frag` | MIT |
| `shadow` | a shadow map with 3 x 3 percentage-closer filtering, function calls in loops | Sascha Willems, `shadowmapping/scene.frag` | MIT |
| `gltf_pbr` | glTF metallic-roughness PBR: 2 cube maps with mips, a lookup table, 4 punctual lights | Khronos glTF Sample Renderer, `pbr.frag`, `brdf.glsl`, `ibl.glsl`, `punctual.glsl` | Apache-2.0 |
| `cas` | contrast adaptive sharpening: bit tricks on floats (`bitcast`), 4 pixels per invocation | AMD FidelityFX CAS, `ffx_cas.h` (GLSL, HLSL) | MIT |
| `easu` | FSR 1 upsampling by 1.5: 12 `gather`s, a long chain of math | AMD FidelityFX FSR 1, `ffx_fsr1.h` | MIT |
| `rcas` | FSR 1 sharpening: texel loads, per-channel limits | AMD FidelityFX FSR 1, `ffx_fsr1.h` | MIT |
| `bloom_down` | the first bloom downsample: 13 taps, Karis average, soft threshold | Bevy, `bloom.wesl` | MIT or Apache-2.0 |
| `bloom_up` | the bloom upsample: a 3 x 3 tent | Bevy, `bloom.wesl` | MIT or Apache-2.0 |
| `tonemap` | color grading by sections, fitted ACES (matrices), dither | Bevy, `tonemapping.wesl`, `tonemapping_frag.wesl` | MIT or Apache-2.0 |
| `taa` | temporal anti-aliasing: reprojection, Catmull-Rom, variance clipping, 2 render targets | Bevy, `taa.wesl` | MIT or Apache-2.0 |
| `nbody` | N-body gravity: workgroup memory, barriers, `pow` | Sascha Willems, `computenbody/particle_calculate.comp` (GLSL, HLSL) | MIT |
| `cloth` | cloth springs to 8 neighbours: many branches, two buffers of 64-byte structs | Sascha Willems, `computecloth/cloth.comp` | MIT |
| `scan` | the downsweep of a prefix sum: subgroup scans, shuffles, bit counts, workgroup memory | Thomas Smith, GPUPrefixSums, `rts.wgsl` | MIT |

The upstream files are in `upstream/`, together with their licences. The table below gives each project's commit:

| project | upstream | commit |
|---|---|---|
| Sascha Willems, Vulkan C++ examples | https://github.com/SaschaWillems/Vulkan | 4415c09b08f3042d12c018944cc6641e1cca07d3 |
| Khronos glTF Sample Renderer | https://github.com/KhronosGroup/glTF-Sample-Renderer | 82d229b66428194190e5d8d99c406c4651cdd4c5 |
| AMD FidelityFX CAS | https://github.com/GPUOpen-Effects/FidelityFX-CAS | 9fabcc9a2c45f958aff55ddfda337e74ef894b7f |
| AMD FidelityFX FSR 1 | https://github.com/GPUOpen-Effects/FidelityFX-FSR | a21ffb8f6c13233ba336352bdff293894c706575 |
| Bevy | https://github.com/bevyengine/bevy | 137b7782eeabdac1939706a4ef2dc7af3ed5f939 |
| GPUPrefixSums | https://github.com/b0nes164/GPUPrefixSums | 98d93a4e9ed2f3c8353119515bf9be90a2e137ad |

Where an original cannot run as it is, `orig/` holds the smallest change that lets it run:

- `gltf_pbr.frag` keeps the branches of `pbr.frag` that a metallic-roughness material without extensions uses, as
  `unifdef` gives them. It adds the functions they call, copied from the other files.
- `shadow.frag` reads the per-vertex inputs of `scene.vert` from a G-buffer, so that it runs as a full-screen pass.
- `bloom.wgsl`, `tonemapping.wgsl` and `taa.wgsl` are the WESL files with their `@if`s resolved, because naga reads
  WGSL and not WESL. TAA reads its depth as a float texture, because Fledge has no depth texture yet.

The ports are in `ports/`. All of the render ports use the same Fledge vertex shader (`ports/fullscreen.fdg`).

```
cd bench/shaders && npm install --no-save gpt-tokenizer && python3 real/bench.py 3
python3 real/bench.py --test     # every version once at a small size, outputs compared (part of tests/shaders.sh)
```

## Method

The inputs come from `scene.py`, which renders a small room with numpy: 7 spheres, a checkered floor and walls,
lit by one light and with shadows. From it come a G-buffer (positions, normals, albedo, material), view-space
data for SSAO, HDR and LDR colors, motion vectors and depth, a 2048² shadow map, a sky cube with 8 mips plus its
diffuse cube, and the split-sum lookup table. The inputs are generated in memory for each size and are not kept.
Render passes draw at 1080p and at 4K: bloom downsamples to half of that, and EASU upsamples from two thirds of it.
The compute shaders run at two problem sizes.

The versions compared:

- `fledge`: `fledge shader --target msl`, given to Metal as it is.
- `fledge via SPIR-V`: `fledge shader --target spirv` (naga), then SPIRV-Cross to MSL.
- `original`: GLSL through `glslangValidator`, or WGSL through `naga`, then SPIRV-Cross to MSL. This is how these
  shaders reach a Mac through MoltenVK or wgpu.
- `hlsl`: the project's own HLSL version, where it has one that glslang's HLSL front end compiles.

Every version is checked against `original`: relative 1e-4 for the compute shaders and FidelityFX, 1e-3 for the
lighting passes, with at most 0.1-0.2% of the values allowed to differ (fast math), and exactly for `scan`. GPU
time comes from Metal's GPU timestamps around a command buffer that holds one dispatch or draw. Each run takes the
median of 30 such buffers, and the table reports the best of the runs, because other agents load the CPU.

Compile time is the best of 10 wall-clock calls: `fledge shader` to MSL or to SPIR-V, `glslangValidator` (GLSL or
HLSL to SPIR-V) and `naga` (WGSL to SPIR-V). Tokens are counted with o200k_base, without comments or blank
lines. For GLSL and HLSL the count is of the preprocessed source, trimmed to the functions that the entry point
reaches (`trim_c` in bench.py), which is the code a person would have to read. The same trimming is applied to
the WGSL originals.

Not measured: Slang and rust-gpu are not installed, and fetching them was not approved. Hand-written MSL does not
exist upstream for any of these shaders. No HLSL column for:

- `ssao`: the upstream HLSL drops the bias against banding, so its result differs.
- `easu` and `rcas`: glslang does not parse the HLSL `ffx_a.h` (it needs dxc).
- `cloth`: through glslang and SPIRV-Cross, its two buffers alias one binding and its push constant is lost.
- `shadow`, `gltf_pbr` and the Bevy shaders: the projects have no HLSL version.

<!-- results -->
