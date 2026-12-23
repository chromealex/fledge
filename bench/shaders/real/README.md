# Real shaders: well-known open-source shaders against their Fledge ports

The five shaders of [bench/shaders](../README.md) were written for the benchmark. The 14 here come from
projects people use: a Vulkan sample collection, the glTF reference renderer, AMD FidelityFX, the Bevy engine
and a GPU prefix-sum library. Each was ported to Fledge by hand, using the same algorithm in the style Fledge
code is normally written. Each port runs on Metal on the same inputs as its original.

| shader | what it stresses | from | licence |
|---|---|---|---|
| `deferred` | lighting of a G-buffer by 6 point lights, a loop over the lights in a uniform block | Sascha Willems, Vulkan, `deferred/deferred.frag` (GLSL, HLSL) | MIT |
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
python3 real/bench.py --keep     # leaves its folder of inputs and pictures, up to 900 MB, otherwise removed at the end
python3 real/native.py           # the machine code of each port and its original, compared (nothing is timed)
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

Whose text each column is: `original` and `hlsl` are the projects' own sources (`upstream/`, or `orig/` where one
file had to be assembled from several or fed from a G-buffer; each says what was changed), and they are not
shortened. The Fledge, Slang and Rust ports are ours, and all three follow one rule: the original's steps in the
original's order, without casts and constructors that the language does not need, and with its own `saturate`,
vector casts and scalar arguments where it has them. No expression is regrouped to save tokens. The originals
carry their projects' style and macros, so a token count against them compares texts, not only languages.
The three ports take the same resources in the same order. Versions and install: [bench/shaders](../README.md).

Every version is checked against `original`: relative 1e-4 for the compute shaders and FidelityFX, 1e-3 for the
lighting passes, with at most 0.1-0.2% of the values allowed to differ (fast math), and exactly for `scan`.
The tolerance is |a - b| <= tol * max(1, |original|): absolute for small values, relative for large ones, the
same for every column, Fledge included. The largest absolute and relative error of each version is in the table
after the GPU times. A version that breaks the tolerance is marked † there, and its time is not ranked.
Two cells break it: `taa` at 4K in Slang through SPIR-V and in rust-gpu, where 0.116% of the values are beyond
1e-3 and 0.1% may be. Its last step, color / (1 - brightest channel), magnifies rounding about a thousand times in
very bright pixels. GPU time comes from Metal's GPU timestamps around a command buffer that holds one dispatch or draw. Each run takes the
median of 30 such buffers, and the table reports the best of the runs, because other agents load the CPU.
The versions take turns: each round runs every version once, in an order that rotates and reverses.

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

## The same math

A port must compute what its original computes, step by step. On 2026-12-19 all 14 ports were compared with their
originals line by line, and 10 were corrected, in both directions:

- Work the original does and the port had saved: `cloth` and `nbody` store, read back and store again; `gltf_pbr`
  computes the light's intensity twice; `shadow` normalizes the light's direction twice; `scan` reads before it
  selects and has separate loops for full and partial blocks; `ssao` multiplies by 0 or 1 instead of branching.
- Work the port had added or ordered differently: `easu` adds the two edge lengths one after the other; `bloom_up`
  and `taa` convert and divide whole vectors; `deferred` starts from the ambient term.

`native.py` checks it without a clock: it compiles both versions to the machine code of this GPU (applegpu_g15d)
and compares the code. Bytes of code:

| Shader | Fledge | Original | Why they differ |
|---|---|---|---|
| nbody | 946 | 946 | the same code, byte for byte |
| rcas | 3106 | 3106 | same size, not the same bytes |
| ssao | 1812 | 1812 | same size, not the same bytes |
| easu | 11372 | 11370 | 2 bytes, not traced |
| shadow | 1458 | 1460 | 2 bytes, not traced |
| tonemap | 1528 | 1530 | 2 bytes, not traced |
| bloom_down | 988 | 984 | 4 bytes, not traced |
| cloth | 3072 | 3076 | 4 bytes, not traced |
| cas | 1936 | 1944 | 8 bytes, not traced |
| bloom_up | 794 | 806 | 12 bytes, not traced |
| taa | 🟢 **2944** | 🔴 3064 | 84 bytes are the NaN-ordered `!=` that naga and SPIRV-Cross write; about 34 are `any` against `\ | \ | ` |
| scan | 🟢 **2268** | 🔴 2724 | 440 bytes are naga's loop counters and zeroed workgroup memory |
| deferred | 2076 | 2034 | 42 bytes, not traced |
| gltf_pbr | 🟢 **4972** | 🔴 5160 | 188 bytes, not traced |

So `scan` does not compare the languages alone: what naga adds for safety changes the code that runs. One more
difference comes from Fledge itself: a fragment shader returns a vec4, where `ssao` writes one float. `deferred` and
`gltf_pbr` have their lights in a uniform block, as the originals do. Until 2026-12-19 the ports had them in a storage
buffer, and their code was shorter for that reason alone (1490 and 2314 bytes; the originals with a storage buffer: 1498
and 2312).

The Fledge ports were then written without needless casts; the machine code of all 14 stayed the same, byte for
byte. The Slang and Rust ports got the same corrections.

## What the numbers say

The ports were corrected on 2026-12-19 to take exactly their original's steps, and then written without needless
casts in all three languages. GPU and compile times of the earlier ports are not shown; the current ones are to be
measured. Errors, tokens and lines are of the current sources.

Source size: the Fledge port has fewer lines than the Slang port in all 14 shaders, and fewer tokens in 8 of 14; in
the other 6 it has at most 3% more (`gltf_pbr`), and up to 10% fewer (`bloom_up`). It has fewer tokens than the Rust
port in all 14, by 2% (`taa`) to 42% (`ssao`). Fledge needs the padding of a uniform struct written out as fields
(spec/shaders.md), which Slang adds by itself; the ports write those fields on the line of the field they follow.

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

- depth textures: `taa` reads its depth from a float texture.
- `any` and `!=` on vectors.
- push constants: the Vulkan originals' push constants become a uniform buffer.
- a helper function cannot take an `image2d`. This is a WGSL limit, and it is now reported as FDG0013.

## Results

<!-- results -->

Measured on Apple M3 Ultra, macOS 15.6, 2026-12-21, load 11; GPU time: best of 3 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

Not measured yet for the current ports.

### largest difference from the original

Absolute / relative to max(1, |original|); a row that fails its tolerance also shows the share of values beyond it.

| | fledge | fledge via SPIR-V | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|
| deferred 1080p | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 6.4e-06 / 3.4e-06 |
| deferred 4K | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 1.2e-05 / 5.2e-06 |
| ssao 1080p | 1.2e-07 / 1.2e-07 | 0 / 0 | – | 0.016 / 0.016 | 1.2e-07 / 1.2e-07 | 0 / 0 |
| ssao 4K | 1.2e-07 / 1.2e-07 | 0 / 0 | – | 8.8e-06 / 8.8e-06 | 1.2e-07 / 1.2e-07 | 7.7e-05 / 7.7e-05 |
| shadow 1080p | 6e-08 / 6e-08 | 6e-08 / 6e-08 | – | 0.03 / 0.03 | 0.03 / 0.03 | 3e-07 / 3e-07 |
| shadow 4K | 6e-08 / 6e-08 | 6e-08 / 6e-08 | – | 0.031 / 0.031 | 0.031 / 0.031 | 3e-07 / 3e-07 |
| gltf_pbr 1080p | 0 / 0 | 0 / 0 | – | 0.00012 / 3.3e-07 | 0.00012 / 3.3e-07 | 0.039 / 0.00086 |
| gltf_pbr 4K | 0 / 0 | 0 / 0 | – | 0.00049 / 3.7e-07 | 0.00049 / 3.7e-07 | 0.21 / 0.0015 |
| cas 1080p | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| cas 4K | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| easu 1080p | 0 / 0 | 0 / 0 | – | 0 / 0 | 0 / 0 | 3e-07 / 3e-07 |
| easu 4K | 0 / 0 | 0 / 0 | – | 0 / 0 | 0 / 0 | 3e-07 / 3e-07 |
| rcas 1080p | 0 / 0 | 0 / 0 | – | 0 / 0 | 0 / 0 | 0 / 0 |
| rcas 4K | 0 / 0 | 0 / 0 | – | 0 / 0 | 0 / 0 | 0 / 0 |
| bloom_down 1080p | 0 / 0 | 0 / 0 | – | 2.9e-06 / 3.9e-07 | 2.9e-06 / 3.9e-07 | 2.9e-06 / 4e-07 |
| bloom_down 4K | 0 / 0 | 0 / 0 | – | 2.9e-06 / 4e-07 | 2.9e-06 / 4e-07 | 2.9e-06 / 3.9e-07 |
| bloom_up 1080p | 0 / 0 | 0 / 0 | – | 0 / 0 | 0 / 0 | 0 / 0 |
| bloom_up 4K | 0 / 0 | 0 / 0 | – | 0 / 0 | 0 / 0 | 0 / 0 |
| tonemap 1080p | 3.6e-07 / 3.6e-07 | 0 / 0 | – | 3.6e-07 / 3.6e-07 | 7.2e-07 / 7.2e-07 | 6e-07 / 6e-07 |
| tonemap 4K | 3.6e-07 / 3.6e-07 | 0 / 0 | – | 3.6e-07 / 3.6e-07 | 7.7e-07 / 7.7e-07 | 6e-07 / 6e-07 |
| taa 1080p | 0 / 0 | 0 / 0 | – | 0 / 0 | 1.6 / 0.026 | 2 / 0.034 |
| taa 4K | 0 / 0 | 0 / 0 | – | 0 / 0 | 1.3 / 0.021 † 0.116% | 2 / 0.034 † 0.116% |
| nbody 16K | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 7.2e-07 / 3.5e-07 |
| nbody 64K | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 9.5e-07 / 4e-07 |
| cloth 200x200 | 0 / 0 | 0 / 0 | – | 1.2e-07 / 1.2e-07 | 0 / 0 | 1.2e-07 / 1.2e-07 |
| cloth 1000x1000 | 0 / 0 | 0 / 0 | – | 1.8e-07 / 1.8e-07 | 0 / 0 | 1.8e-07 / 1.8e-07 |
| scan 4M | 0 / 0 | 0 / 0 | – | 0 / 0 | 0 / 0 | 0 / 0 |
| scan 16M | 0 / 0 | 0 / 0 | – | 0 / 0 | 0 / 0 | 0 / 0 |

### compile time, ms

Not measured yet for the current ports.

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 11" -->
![source, tokens (o200k_base)](../../charts/real-shaders-tokens.svg)

| | fledge | original | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|
| deferred | 🟢 **413** | 513 | 533 | 🟢 **409** | 🔴 588 |
| ssao | 🟢 **409** | 565 | – | 445 | 🔴 706 |
| shadow | 🟢 **514** | 636 | – | 🟢 **507** | 🔴 736 |
| gltf_pbr | 🟢 **1727** | 🔴 3319 | – | 🟢 **1681** | 2287 |
| cas | 🟢 **589** | 🔴 4965 | 🔴 4873 | 636 | 751 |
| easu | 🟢 **2118** | 🔴 3516 | – | 2294 | 2245 |
| rcas | 🟢 **624** | 🔴 2078 | – | 🟢 **629** | 756 |
| bloom_down | 🟢 **653** | 🔴 1072 | – | 🟢 **642** | 803 |
| bloom_up | 🟢 **308** | 🔴 500 | – | 343 | 412 |
| tonemap | 🟢 **970** | 🔴 1423 | – | 🟢 **954** | 1192 |
| taa | 🟢 **1730** | 🔴 2169 | – | 🟢 **1780** | 🟢 **1765** |
| nbody | 🟢 **340** | 402 | 487 | 363 | 🔴 522 |
| cloth | 🟢 **996** | 🔴 1238 | – | 🟢 **978** | 1179 |
| scan | 🟢 **989** | 🔴 1329 | – | 1069 | 1266 |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-21, load 11" -->
![source, lines](../../charts/real-shaders-lines.svg)

| | fledge | original | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|
| deferred | 🟢 **42** | 🔴 61 | 🔴 62 | 🟢 **43** | 57 |
| ssao | 🟢 **27** | 🔴 44 | – | 35 | 🔴 45 |
| shadow | 🟢 **39** | 🔴 66 | – | 47 | 53 |
| gltf_pbr | 🟢 **138** | 🔴 286 | – | 145 | 168 |
| cas | 🟢 **40** | 🔴 245 | 🔴 241 | 45 | 56 |
| easu | 🟢 **113** | 🔴 186 | – | 128 | 129 |
| rcas | 🟢 **46** | 🔴 111 | – | 50 | 58 |
| bloom_down | 🟢 **40** | 🔴 72 | – | 43 | 46 |
| bloom_up | 🟢 **23** | 🔴 31 | – | 28 | 27 |
| tonemap | 🟢 **75** | 🔴 115 | – | 🟢 **77** | 90 |
| taa | 🟢 **120** | 🔴 137 | – | 128 | 🟢 **121** |
| nbody | 🟢 **39** | 🔴 56 | 54 | 41 | 🔴 56 |
| cloth | 🟢 **73** | 🔴 112 | – | 80 | 108 |
| scan | 🟢 **98** | 🔴 123 | – | 108 | 115 |
