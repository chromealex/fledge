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
- `slang`: a port to Slang (`ports/NAME.slang`), slangc's own Metal output (`-target metal`), given to Metal as it
  is. Slang lays out constant buffers for Metal by Metal's rules, so the benchmark fills this column's buffers by
  the offsets of Slang's reflection, as a Slang host does; the data are the same.
- `slang via SPIR-V`: the same port, `slangc -target spirv`, then SPIRV-Cross to MSL.
- `rust-gpu`: a port to Rust (`ports/NAME.rs`, one crate each in `../rust-gpu/shaders`), compiled by rust-gpu to
  SPIR-V, then the same SPIRV-Cross call to MSL. Slices are bounds-checked, as in Rust; SPIRV-Cross reads their
  lengths from a buffer of buffer sizes, which the host fills.

The Slang and Rust ports follow the Fledge port (same algorithm, same resources in the same order), written as a
person would write them in each language. Versions and install: [bench/shaders](../README.md).

Every version is checked against `original`: relative 1e-4 for the compute shaders and FidelityFX, 1e-3 for the
lighting passes, with at most 0.1-0.2% of the values allowed to differ (fast math), and exactly for `scan`. GPU
time comes from Metal's GPU timestamps around a command buffer that holds one dispatch or draw. Each run takes the
median of 30 such buffers, and the table reports the best of the runs, because other agents load the CPU.

Compile time is the best of 10 wall-clock calls: `fledge shader` to MSL or to SPIR-V, `glslangValidator` (GLSL or
HLSL to SPIR-V), `naga` (WGSL to SPIR-V), `slangc` (one call per target) and, for rust-gpu, the builder process
(cargo, rustc and the rust-gpu backend) after the port's source is touched. Tokens are counted with o200k_base, without comments or blank
lines. For GLSL and HLSL the count is of the preprocessed source, trimmed to the functions that the entry point
reaches (`trim_c` in bench.py), which is the code a person would have to read. The same trimming is applied to
the WGSL originals.

Hand-written MSL does not exist upstream for any of these shaders. No HLSL column for:

- `ssao`: the upstream HLSL drops the bias against banding, so its result differs.
- `easu` and `rcas`: glslang does not parse the HLSL `ffx_a.h` (it needs dxc).
- `cloth`: through glslang and SPIRV-Cross, its two buffers alias one binding and its push constant is lost.
- `shadow`, `gltf_pbr` and the Bevy shaders: the projects have no HLSL version.

## What the numbers say

The tables below hold the 11 render shaders. The compute shaders (`nbody`, `cloth`, `scan`) pass `--test` but
are not in the tables yet: the shared bench queue did not reach them. To add their rows, run
`job --bench python3 real/bench.py 3 --only nbody,cloth,scan` from bench/shaders, then `python3 real/readme.py`,
`bench/marks.py` and `bench/charts.py` on both READMEs. Earlier unqueued runs showed all of their versions
tied, apart from `scan` at 4M, where Fledge took 0.050 ms against 0.070.

- GPU time: in most rows all versions tie, within 3% or within the noise between runs. Fledge gives Metal the
  code a person would write, and the originals reach Metal through SPIRV-Cross, which also writes plain MSL.
  The rows that differ:
  - `easu` loses: Fledge's MSL is 21% slower at 4K and 34% at 1080p. The SPIR-V route of the same port is just
    as slow, so the cause is in the shape of the port (helper functions, vectors where the original uses
    scalars), not in the MSL emitter. It is listed in QUEUE.md as an input for final tuning.
  - The 1080p rows of `bloom_down` and `bloom_up` lose too, but they tie at 4K. These passes take under 0.2 ms,
    and the difference changes between runs.
- Compile time: `fledge shader` takes 13 to 23 ms, against 70 to 120 ms for glslang. The WGSL originals compile
  in about the same time as the Fledge ports, because naga parses WGSL about as fast as Fledge parses and
  checks its own source.
- Source size: each port needs fewer tokens than its original, from 15% fewer (`taa`) to 86% fewer (`cas`). The
  biggest savings come from the FidelityFX headers, which spell every type and operation as a macro (`AF3`,
  `ASU1`, `AMax3F3`), and from glTF's chain of `#include`s.

## What Fledge lacked, and what was added

To port these shaders, the compiler gained: workgroup arrays (`@workgroup(n)`), `barrier()` and
`storage_barrier()`, subgroup operations, `bitcast_*`, bit counts, private arrays (`array(n, x)`), `gather`,
`sample_level`, `texturecube`, and repeating samplers (`sampler(linear, repeat)`). All of them are covered by
tests in `tests/shaders`. Two fixes make the SPIR-V route as fast as direct MSL:

- naga no longer adds a loop counter to every loop, a bounds check to every access, or zeroing of workgroup
  memory. For `nbody` this took the SPIR-V route from 7.3 ms to 5.1 ms.
- MSL `pow` is emitted as `powr`, which, like WGSL's `pow`, is undefined for a negative base. `pow` cost
  `nbody` 3%.

Still missing (the ports work around them; listed in QUEUE.md):

- arrays in a uniform buffer: `deferred` reads its lights from a storage buffer instead.
- depth textures: `taa` reads its depth from a float texture.
- constant texel offsets in `sample`: Bevy's bloom offsets its UV instead.
- `?:`, and `any` or `!=` on vectors.
- push constants: the Vulkan originals' push constants become a uniform buffer.
- a helper function cannot take an `image2d`. This is a WGSL limit, and it is now reported as FDG0013.

<!-- results -->

Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19; GPU time: best of 3 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19" -->
![GPU time, ms](../../charts/real-shaders-gpu-time.svg)

| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| deferred 1080p | 🟢 **0.165** | 🔴 0.172 | 🔴 0.173 | 🟢 **0.167** |
| deferred 4K | 0.614 | 0.608 | 0.61 | 0.612 |
| ssao 1080p | 1.12 | 1.12 | 1.12 | – |
| ssao 4K | 6.09 | 6.07 | 6.08 | – |
| shadow 1080p | 0.255 | 0.249 | 0.254 | – |
| shadow 4K | 0.784 | 0.784 | 0.784 | – |
| gltf_pbr 1080p | 0.231 | 🔴 0.239 | 🟢 **0.224** | – |
| gltf_pbr 4K | 0.785 | 0.792 | 0.794 | – |
| cas 1080p | 0.0988 | 0.0973 | 0.0965 | 0.0987 |
| cas 4K | 0.346 | 0.348 | 0.348 | 0.343 |
| easu 1080p | 🔴 0.259 | 0.236 | 🟢 **0.193** | – |
| easu 4K | 🔴 0.735 | 🔴 0.747 | 🟢 **0.606** | – |
| rcas 1080p | 🔴 0.0998 | 🟢 **0.0966** | 🟢 **0.0962** | – |
| rcas 4K | 0.354 | 0.361 | 0.358 | – |
| bloom_down 1080p | 🔴 0.0984 | 0.0908 | 🟢 **0.077** | – |
| bloom_down 4K | 🟢 **0.229** | 🔴 0.245 | 🟢 **0.233** | – |
| bloom_up 1080p | 🔴 0.18 | 🔴 0.182 | 🟢 **0.144** | – |
| bloom_up 4K | 0.485 | 0.49 | 0.484 | – |
| tonemap 1080p | 0.0902 | 0.0895 | 0.0895 | – |
| tonemap 4K | 0.286 | 0.286 | 0.286 | – |
| taa 1080p | 0.226 | 0.225 | 0.229 | – |
| taa 4K | 0.824 | 0.822 | 0.836 | – |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19" -->
![compile time, ms](../../charts/real-shaders-compile-time.svg)

| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| deferred | 🟢 **13.4** | 14.1 | 🔴 73.5 | 33.0 |
| ssao | 🟢 **13.9** | 15.5 | 🔴 76.4 | – |
| shadow | 🟢 **13.4** | 14.8 | 🔴 74.2 | – |
| gltf_pbr | 🟢 **15.8** | 16.5 | 🔴 72.8 | – |
| cas | 🟢 **13.0** | 13.5 | 78.9 | 🔴 118.8 |
| easu | 🟢 **13.8** | 15.2 | 🔴 83.8 | – |
| rcas | 🟢 **18.0** | 19.4 | 🔴 86.7 | – |
| bloom_down | 17.8 | 🔴 20.5 | 🟢 **16.7** | – |
| bloom_up | 🔴 22.5 | 🟢 **21.6** | 🟢 **21.0** | – |
| tonemap | 13.9 | 🔴 14.5 | 🟢 **12.2** | – |
| taa | 🔴 19.9 | 19.2 | 🟢 **16.5** | – |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19" -->
![source, tokens (o200k_base)](../../charts/real-shaders-tokens.svg)

| | fledge | original | hlsl |
|---|---:|---:|---:|
| deferred | 🟢 **409** | 513 | 🔴 533 |
| ssao | 🟢 **415** | 🔴 565 | – |
| shadow | 🟢 **529** | 🔴 636 | – |
| gltf_pbr | 🟢 **1835** | 🔴 3319 | – |
| cas | 🟢 **690** | 🔴 4965 | 🔴 4873 |
| easu | 🟢 **2354** | 🔴 3516 | – |
| rcas | 🟢 **717** | 🔴 2078 | – |
| bloom_down | 🟢 **837** | 🔴 1072 | – |
| bloom_up | 🟢 **333** | 🔴 500 | – |
| tonemap | 🟢 **1036** | 🔴 1423 | – |
| taa | 🟢 **1835** | 🔴 2169 | – |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19" -->
![source, lines](../../charts/real-shaders-lines.svg)

| | fledge | original | hlsl |
|---|---:|---:|---:|
| deferred | 🟢 **43** | 🔴 61 | 🔴 62 |
| ssao | 🟢 **29** | 🔴 44 | – |
| shadow | 🟢 **41** | 🔴 66 | – |
| gltf_pbr | 🟢 **142** | 🔴 286 | – |
| cas | 🟢 **49** | 🔴 245 | 🔴 241 |
| easu | 🟢 **138** | 🔴 186 | – |
| rcas | 🟢 **46** | 🔴 111 | – |
| bloom_down | 🟢 **49** | 🔴 72 | – |
| bloom_up | 🟢 **24** | 🔴 31 | – |
| tonemap | 🟢 **84** | 🔴 115 | – |
| taa | 🟢 **121** | 🔴 137 | – |
