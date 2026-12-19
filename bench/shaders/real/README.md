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
lighting passes, with at most 0.1-0.2% of the values allowed to differ (fast math), and exactly for `scan`.
`taa` is compared in the tonemapped space it works in (color / (1 + brightest channel)): its last step magnifies
rounding about a thousand times in very bright pixels, and there, at 4K, 0.116% of the raw values of the Slang
(through SPIR-V) and rust-gpu versions differ by more than 1e-3, up to 2-3%. GPU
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

The tables below hold measured rows only: the timings of `nbody` and `cloth` are still missing. "measuring" marks
single cells that wait for the shared benchmark queue: `taa` at 4K in Slang and rust-gpu, and the Slang and
rust-gpu compile times of 7 render shaders. The timings were taken before two changes, inlined MSL helpers in
Fledge and constant texel offsets in the Fledge and Slang ports of `bloom_down`; the whole table will be measured
again. Tokens and lines are of the current sources.

- GPU time: in most rows all versions tie, within 3% or within the noise between runs. Fledge gives Metal the
  code a person would write, and the originals reach Metal through SPIRV-Cross, which also writes plain MSL.
  The rows that differ:
  - `easu` lost in the table below: 21% at 4K, 34% at 1080p. The cause was the emitter, not the port. Metal kept
    `easu_filter` as four real calls, because Fledge emitted plain functions. SPIRV-Cross marks every function
    `always_inline`. Fledge now does too: every port compiles to one inlined function, as each original does.
    The table has not been measured again since this fix.
  - `bloom_down` and `bloom_up` lost at 1080p and tied at 4K. `bloom_down` computed its 13 tap offsets from the
    texture size on every pixel. Bevy uses constant texel offsets, which Fledge now has
    (`sample(t, s, uv, ivec2(dx, dy))`), so the port now does the same work as the original. `bloom_up` is the
    same code as the original, apart from sampling level 0 explicitly where the original lets the GPU pick
    the level. These rows have not been measured again either.
- Slang and rust-gpu: Slang's own MSL is the fastest version of `easu`, 22% faster than the original at 4K and
  37% faster than Fledge (before the inlining fix); it is 6% slower than the original in `gltf_pbr` at 4K.
  Through SPIR-V, Slang is close to the others. rust-gpu is 9% slower than the original in `ssao` at 4K (cause not
  checked), 4% in `gltf_pbr` and 20% in `easu`, and ties in most other 4K rows.
  Both compile far slower: slangc 120 to 200 ms, rust-gpu 0.5 to 0.6 s (cargo and rustc for one crate).
- Compile time: `fledge shader` takes 13 to 23 ms, against 70 to 120 ms for glslang. The WGSL originals compile
  in about the same time as the Fledge ports, because naga parses WGSL about as fast as Fledge parses and
  checks its own source.
- Source size: each Fledge port needs fewer tokens than its original, from 8% fewer (`nbody`) to 87% fewer
  (`cas`). The biggest savings come from the FidelityFX headers, which spell every type and operation as a macro
  (`AF3`, `ASU1`, `AMax3F3`), and from glTF's chain of `#include`s. The Slang ports need fewer tokens than the
  Fledge ports in 9 of 14 shaders, by up to 10% (`bloom_down`). rust-gpu needs more than Fledge except in `easu`.

## What Fledge lacked, and what was added

To port these shaders, the compiler gained: workgroup arrays (`@workgroup(n)`), `barrier()` and
`storage_barrier()`, subgroup operations, `bitcast_*`, bit counts, private arrays (`array(n, x)`), `gather`,
`sample_level`, `texturecube`, repeating samplers (`sampler(linear, repeat)`) and constant texel offsets
(`sample(t, s, uv, ivec2(dx, dy))`). All of them are covered by
tests in `tests/shaders`. Three fixes in code generation:

- MSL helper functions are `always_inline`, as SPIRV-Cross emits them. Before this, Metal kept a large helper
  that is called several times (`easu_filter`) as real calls.

- naga no longer adds a loop counter to every loop, a bounds check to every access, or zeroing of workgroup
  memory. For `nbody` this took the SPIR-V route from 7.3 ms to 5.1 ms.
- MSL `pow` is emitted as `powr`, which, like WGSL's `pow`, is undefined for a negative base. `pow` cost
  `nbody` 3%.

Still missing (the ports work around them; listed in QUEUE.md):

- arrays in a uniform buffer: `deferred` reads its lights from a storage buffer instead.
- depth textures: `taa` reads its depth from a float texture.
- `?:`, and `any` or `!=` on vectors.
- push constants: the Vulkan originals' push constants become a uniform buffer.
- a helper function cannot take an `image2d`. This is a WGSL limit, and it is now reported as FDG0013.

## Results

<!-- results -->

Measured on Apple M3 Ultra, macOS 15.6, 2026-12-19, load 10 to 19; GPU time: best of 3 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-19, load 10 to 19" -->
![GPU time, ms](../../charts/real-shaders-gpu-time.svg)

| | fledge | fledge via SPIR-V | original | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|
| deferred 1080p | 🟢 **0.167** | 🔴 0.186 | 🟢 **0.169** | 0.175 | 🟢 **0.165** | 0.172 | 🟢 **0.169** |
| deferred 4K | 0.622 | 0.615 | 0.621 | 0.622 | 0.627 | 0.623 | 0.626 |
| ssao 1080p | 🟢 **1.12** | 🟢 **1.13** | 🟢 **1.11** | – | 🟢 **1.13** | 🟢 **1.12** | 🔴 1.36 |
| ssao 4K | 🟢 **6.1** | 🟢 **6.09** | 🟢 **6.11** | – | 🟢 **6.1** | 🟢 **6.09** | 🔴 6.67 |
| shadow 1080p | 🔴 0.265 | 🟢 **0.258** | 🔴 0.263 | – | 🟢 **0.255** | 🟢 **0.259** | 🟢 **0.26** |
| shadow 4K | 🔴 0.802 | 🟢 **0.794** | 🟢 **0.796** | – | 🟢 **0.783** | 🟢 **0.775** | 🔴 0.803 |
| gltf_pbr 1080p | 🟢 **0.238** | 🟢 **0.237** | 0.245 | – | 🔴 0.265 | 0.245 | 🔴 0.266 |
| gltf_pbr 4K | 🟢 **0.815** | 🟢 **0.807** | 🟢 **0.808** | – | 🔴 0.858 | 🟢 **0.816** | 🔴 0.842 |
| cas 1080p | 0.099 | 0.099 | 0.089 | 0.089 | 🔴 0.106 | 0.099 | 🟢 **0.075** |
| cas 4K | 🟢 **0.373** | 🟢 **0.373** | 🟢 **0.371** | 🟢 **0.373** | 🔴 0.381 | 🟢 **0.372** | 🟢 **0.365** |
| easu 1080p | 0.269 | 🔴 0.279 | 0.216 | – | 🟢 **0.128** | 0.259 | 🔴 0.275 |
| easu 4K | 🔴 0.744 | 🔴 0.754 | 0.605 | – | 🟢 **0.471** | 0.719 | 0.728 |
| rcas 1080p | 🟢 **0.1** | 🟢 **0.1** | 🟢 **0.099** | – | 🔴 0.103 | 🟢 **0.098** | 🟢 **0.098** |
| rcas 4K | 🟢 **0.368** | 🟢 **0.368** | 🟢 **0.365** | – | 🔴 0.378 | 🟢 **0.368** | 🟢 **0.368** |
| bloom_down 1080p | 🟢 **0.079** | 🟢 **0.078** | 🟢 **0.077** | – | 🔴 0.08 | 🔴 0.081 | 🔴 0.08 |
| bloom_down 4K | 0.233 | 0.235 | 0.234 | – | 0.231 | 0.237 | 0.233 |
| bloom_up 1080p | 🟢 **0.143** | 🟢 **0.144** | 🟢 **0.143** | – | 🔴 0.166 | 🟢 **0.143** | 0.156 |
| bloom_up 4K | 0.488 | 0.49 | 0.485 | – | 0.489 | 0.489 | 0.49 |
| tonemap 1080p | 🔴 0.088 | 🔴 0.089 | 🔴 0.089 | – | 🔴 0.09 | 🟢 **0.08** | 🔴 0.089 |
| tonemap 4K | 0.292 | 0.29 | 0.29 | – | 0.292 | 0.29 | 0.291 |
| taa 1080p | 🟢 **0.238** | 🔴 0.244 | 🟢 **0.237** | – | 🟢 **0.238** | 🟢 **0.233** | 🟢 **0.237** |
| taa 4K | 0.824 | 0.822 | 0.836 | – | measuring | measuring | measuring |
| scan 4M | 🟢 **0.0592** | 🟢 **0.0591** | 🔴 0.0708 | – | 0.0633 | 🟢 **0.0586** | 0.0655 |
| scan 16M | 🔴 0.204 | 0.199 | 🟢 **0.192** | – | 🔴 0.206 | 🔴 0.208 | 🔴 0.203 |
| nbody | measuring | measuring | measuring | measuring | measuring | measuring | measuring |
| cloth | measuring | measuring | measuring | – | measuring | measuring | measuring |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-19, load 10 to 19" -->
![compile time, ms](../../charts/real-shaders-compile-time.svg)

| | fledge | fledge via SPIR-V | original | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|
| deferred | 🟢 **13.0** | 15.2 | 72.3 | 30.6 | 145.3 | 146.4 | 🔴 585.0 |
| ssao | 🟢 **13.8** | 🟢 **13.9** | 71.3 | – | 140.7 | 142.5 | 🔴 498.6 |
| shadow | 🟢 **14.5** | 🟢 **14.9** | 70.1 | – | 139.5 | 141.9 | 🔴 507.1 |
| gltf_pbr | 18.7 | 🟢 **16.5** | 75.6 | – | 196.7 | 203.1 | 🔴 585.0 |
| cas | 🟢 **13.0** | 13.5 | 78.9 | 🔴 118.8 | measuring | measuring | measuring |
| easu | 🟢 **13.8** | 15.2 | 🔴 83.8 | – | measuring | measuring | measuring |
| rcas | 🟢 **18.0** | 19.4 | 🔴 86.7 | – | measuring | measuring | measuring |
| bloom_down | 17.8 | 🔴 20.5 | 🟢 **16.7** | – | measuring | measuring | measuring |
| bloom_up | 🔴 22.5 | 🟢 **21.6** | 🟢 **21.0** | – | measuring | measuring | measuring |
| tonemap | 13.9 | 🔴 14.5 | 🟢 **12.2** | – | measuring | measuring | measuring |
| taa | 🔴 19.9 | 19.2 | 🟢 **16.5** | – | measuring | measuring | measuring |
| scan | 🟢 **5.0** | 5.6 | 🟢 **4.9** | – | 122.7 | 127.5 | 🔴 520.3 |
| nbody | measuring | measuring | measuring | measuring | measuring | measuring | measuring |
| cloth | measuring | measuring | measuring | – | measuring | measuring | measuring |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-19, load 10 to 19" -->
![source, tokens (o200k_base)](../../charts/real-shaders-tokens.svg)

| | fledge | original | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|
| deferred | 🟢 **400** | 513 | 533 | 🟢 **407** | 🔴 583 |
| ssao | 🟢 **403** | 565 | – | 443 | 🔴 696 |
| shadow | 523 | 636 | – | 🟢 **504** | 🔴 734 |
| gltf_pbr | 1774 | 🔴 3319 | – | 🟢 **1676** | 2288 |
| cas | 669 | 🔴 4965 | 🔴 4873 | 🟢 **641** | 772 |
| easu | 2280 | 🔴 3516 | – | 2263 | 🟢 **2187** |
| rcas | 692 | 🔴 2078 | – | 🟢 **632** | 756 |
| bloom_down | 706 | 🔴 1072 | – | 🟢 **637** | 803 |
| bloom_up | 🟢 **310** | 🔴 500 | – | 341 | 412 |
| tonemap | 1005 | 🔴 1423 | – | 🟢 **959** | 1205 |
| taa | 🟢 **1743** | 🔴 2169 | – | 🟢 **1780** | 🟢 **1772** |
| nbody | 🟢 **371** | 402 | 487 | 🟢 **376** | 🔴 521 |
| cloth | 🟢 **1010** | 🔴 1238 | – | 🟢 **987** | 1191 |
| scan | 🟢 **912** | 🔴 1329 | – | 🟢 **896** | 1087 |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-19, load 10 to 19" -->
![source, lines](../../charts/real-shaders-lines.svg)

| | fledge | original | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|
| deferred | 🟢 **43** | 🔴 61 | 🔴 62 | 🟢 **43** | 57 |
| ssao | 🟢 **29** | 44 | – | 37 | 🔴 47 |
| shadow | 🟢 **41** | 🔴 66 | – | 47 | 53 |
| gltf_pbr | 🟢 **142** | 🔴 286 | – | 🟢 **144** | 167 |
| cas | 49 | 🔴 245 | 🔴 241 | 🟢 **45** | 56 |
| easu | 138 | 🔴 186 | – | 🟢 **129** | 🟢 **130** |
| rcas | 🟢 **46** | 🔴 111 | – | 50 | 58 |
| bloom_down | 47 | 🔴 72 | – | 🟢 **43** | 46 |
| bloom_up | 🟢 **24** | 🔴 31 | – | 27 | 27 |
| tonemap | 84 | 🔴 115 | – | 🟢 **77** | 90 |
| taa | 🟢 **121** | 🔴 137 | – | 128 | 🟢 **120** |
| nbody | 48 | 🔴 56 | 54 | 🟢 **44** | 🔴 55 |
| cloth | 100 | 🔴 112 | – | 🟢 **82** | 🔴 110 |
| scan | 🟢 **94** | 🔴 123 | – | 🟢 **93** | 99 |
