# Benchmarks of GPU shaders

Five classic shaders written in Fledge and, by hand, in Metal Shading Language, WGSL, GLSL and HLSL (`src/`):

- `blur`: a 5 x 5 Gaussian blur of a 2048 x 2048 rgba32float texture into an image (texture loads, stores).
- `mandel`: the Mandelbrot set, 2048 x 2048 pixels, up to 256 iterations (a data-dependent loop).
- `pbr`: a lit sphere, GGX, Smith and Schlick, in a fragment shader over 2048 x 2048 pixels (a uniform, math).
- `reduce`: the sum of 16M floats; each of 64k invocations adds every 64k-th value (memory bandwidth).
- `particles`: one step of 4M particles, structs of `vec3`s in a storage buffer.

```
cd bench/shaders && npm install --no-save gpt-tokenizer && python3 bench.py 5
```

Everything runs on Metal (`tests/shaders/host/metalrun.m`) on the same inputs. `fledge` and `msl` are given to
Metal as they are; the rest go through SPIR-V (`naga` for WGSL and for `fledge via SPIR-V`, `glslangValidator`
for GLSL and HLSL) and SPIRV-Cross back to MSL, the road such shaders take to a Mac. The output of every version
is compared with the hand-written MSL (relative 1e-4, PBR 1e-3; at most 0.1% of the pixels of `mandel` and `pbr`
may differ, from fast math). GPU time: Metal's GPU timestamps of a command buffer with one dispatch or draw, the
median of 100, then the median of the runs.

Compile time is the wall time of one call of each compiler: `fledge shader` to MSL or SPIR-V, `xcrun metal -c`
(MSL to AIR, which also optimizes, so it is not the same work), `naga` (WGSL to SPIR-V), `glslangValidator` (GLSL
to SPIR-V, two calls for the two files of `pbr`; HLSL to SPIR-V, one call per entry point). Tokens: o200k_base,
without comments and blank lines (`tokens.cjs`); lines without comments and blank lines.

Not measured: Slang and rust-gpu. Neither is installed here (no Homebrew formula for Slang; rust-gpu needs its own
nightly toolchain and codegen backend), and fetching their binaries or toolchains was not approved for this run.

Fledge generates the MSL a person would write, so it runs as fast as the hand-written shader. Going through
SPIR-V makes `blur` take twice as long and `mandel` half again as long: naga puts a counter on every loop that it cannot prove ends
(`force_loop_bounding`), and SPIRV-Cross keeps it; glslang does not. HLSL needs fewer tokens in `pbr` and
`mandel` because a `cbuffer`'s fields are global names; WGSL needs the most, mostly for `vec3<f32>` and the
`@group(0) @binding(n) var<...>` line of every resource.

Apple M3 Ultra, macOS 15.6, naga 31 (`naga-cli`), glslang 16.6, SPIRV-Cross from Homebrew, 2026-12-18, load 17 to 22
(other agents), so 3 runs instead of 5.
### GPU time, ms

<!-- chart: shaders-gpu-time unit=" ms" title="shaders: GPU time, ms" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![shaders: GPU time, ms](../charts/shaders-gpu-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **0.342** | 🔴 0.655 | 🟢 **0.343** | 🔴 0.661 | 🟢 **0.341** | 🟢 **0.344** |
| mandel | 🟢 **0.331** | 🔴 0.485 | 🟢 **0.331** | 🔴 0.489 | 🟢 **0.339** | 0.342 |
| pbr | 🟢 **0.0432** | 🔴 0.0558 | 🟢 **0.0437** | 🟢 **0.0437** | 🟢 **0.0434** | 🟢 **0.0431** |
| reduce | 🟢 **0.118** | 0.128 | 0.124 | 0.133 | 0.127 | 🔴 0.139 |
| particles | 0.378 | 0.374 | 0.378 | 0.373 | 0.375 | 0.379 |

### compile time, ms

<!-- chart: shaders-compile-time unit=" ms" title="shaders: compile time, ms" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![shaders: compile time, ms](../charts/shaders-compile-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **5.1** | 5.4 | 🔴 108.9 | 5.8 | 72.0 | 22.5 |
| mandel | 6.5 | 🟢 **6.0** | 32.4 | 6.4 | 🔴 70.6 | 22.8 |
| pbr | 🟢 **5.6** | 6.1 | 36.1 | 6.4 | 🔴 148.3 | 51.9 |
| reduce | 8.5 | 🟢 **7.6** | 41.9 | 8.7 | 🔴 81.2 | 26.4 |
| particles | 🟢 **6.6** | 8.4 | 41.4 | 8.2 | 🔴 83.6 | 29.7 |

### source, tokens (o200k_base)

<!-- chart: shaders-tokens unit="" title="shaders: source, tokens (o200k_base)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![shaders: source, tokens (o200k_base)](../charts/shaders-tokens.svg)

| | fledge | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|
| blur | 🟢 **219** | 257 | 🔴 283 | 260 | 259 |
| mandel | 🟢 **221** | 237 | 🔴 277 | 244 | 🟢 **219** |
| pbr | 719 | 🔴 758 | 🔴 771 | 692 | 🟢 **671** |
| reduce | 🟢 **113** | 134 | 🔴 172 | 145 | 126 |
| particles | 🟢 **178** | 204 | 🔴 227 | 191 | 🟢 **180** |

### source, lines

<!-- chart: shaders-lines unit="" title="shaders: source, lines" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![shaders: source, lines](../charts/shaders-lines.svg)

| | fledge | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|
| blur | 🟢 **23** | 26 | 25 | 26 | 🔴 27 |
| mandel | 🟢 **21** | 22 | 23 | 🔴 24 | 🟢 **21** |
| pbr | 53 | 53 | 53 | 52 | 52 |
| reduce | 🟢 **18** | 🟢 **18** | 19 | 🔴 23 | 🟢 **18** |
| particles | 🟢 **27** | 30 | 29 | 🔴 31 | 28 |

### MSL given to Metal, KB

<!-- chart: shaders-msl-size unit=" KB" title="shaders: MSL given to Metal, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![shaders: MSL given to Metal, KB](../charts/shaders-msl-size.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **0.9** | 🔴 1.7 | 🟢 **0.9** | 1.6 | 1.2 | 1.4 |
| mandel | 🟢 **0.7** | 🔴 1.4 | 🟢 **0.7** | 🔴 1.4 | 1.3 | 1.1 |
| pbr | 🟢 **1.9** | 🔴 3.6 | 🟢 **1.9** | 3.0 | 2.9 | 2.5 |
| reduce | 🟢 **0.5** | 🔴 0.9 | 🟢 **0.5** | 🔴 0.9 | 0.6 | 0.8 |
| particles | 🟢 **0.7** | 0.9 | 0.8 | 0.9 | 🔴 1.1 | 🔴 1.1 |

### SPIR-V, KB

<!-- chart: shaders-spirv-size unit=" KB" title="shaders: SPIR-V, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 21.8" -->
![shaders: SPIR-V, KB](../charts/shaders-spirv-size.svg)

| | fledge via SPIR-V | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|
| blur | 🔴 3.5 | 3.0 | 2.9 | 🟢 **2.5** |
| mandel | 🔴 3.3 | 3.1 | 2.9 | 🟢 **2.4** |
| pbr | 5.5 | 🟢 **3.9** | 🔴 6.6 | 🟢 **4.0** |
| reduce | 🔴 2.0 | 🔴 2.0 | 1.8 | 🟢 **1.6** |
| particles | 🟢 **2.1** | 🟢 **2.1** | 🔴 2.9 | 2.4 |
