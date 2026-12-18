# Benchmarks of GPU shaders

Five classic shaders written in Fledge and, by hand, in Metal Shading Language, WGSL, GLSL, HLSL, Slang and Rust
(rust-gpu) (`src/`):

- `blur`: a 5 x 5 Gaussian blur of a 2048 x 2048 rgba32float texture into an image (texture loads, stores).
- `mandel`: the Mandelbrot set, 2048 x 2048 pixels, up to 256 iterations (a data-dependent loop).
- `pbr`: a lit sphere, GGX, Smith and Schlick, in a fragment shader over 2048 x 2048 pixels (a uniform, math).
- `reduce`: the sum of 16M floats; each of 64k invocations adds every 64k-th value (memory bandwidth).
- `particles`: one step of 4M particles, structs of `vec3`s in a storage buffer.

```
cd bench/shaders && npm install --no-save gpt-tokenizer && python3 bench.py 5
```

Slang and rust-gpu live outside the repository (paths in `tools.py`): Slang is the official release
`slang-2026.24.1-macos-aarch64.tar.gz` of github.com/shader-slang/slang (its sha256 matches the release's digest),
unpacked as it is; rust-gpu is `spirv-builder` 0.11.0 (release v0.11.0 of github.com/Rust-GPU/rust-gpu) with the
nightly it pins, `nightly-2026-08-15`, in their own `RUSTUP_HOME` and `CARGO_HOME`. `rust-gpu/builder` builds the
codegen backend once; each shader is a crate in `rust-gpu/shaders` whose source is `src/NAME.rs` (or
`real/ports/NAME.rs`), compiled in release mode for `spirv-unknown-vulkan1.2`.

Everything runs on Metal (`tests/shaders/host/metalrun.m`) on the same inputs. `fledge`, `msl` and `slang`
(slangc's own Metal output, `-target metal`) are given to Metal as they are; the rest go through SPIR-V (`naga`
for WGSL and for `fledge via SPIR-V`, `glslangValidator` for GLSL and HLSL, `slangc -target spirv` for `slang via
SPIR-V`, rust-gpu for `rust-gpu`) and the same SPIRV-Cross call back to MSL, the road such shaders take to a Mac.
Slang lays out a constant buffer for Metal by Metal's rules (a `float3` takes 16 bytes), so the benchmark fills
the `slang` column's buffers as a Slang host does, by the offsets of Slang's reflection (`tools.py`); the data
are the same. The output of every version
is compared with the hand-written MSL (relative 1e-4, PBR 1e-3; at most 0.1% of the pixels of `mandel` and `pbr`
may differ, from fast math). GPU time: Metal's GPU timestamps of a command buffer with one dispatch or draw, the
median of 100, then the median of the runs.

Compile time is the wall time of one call of each compiler: `fledge shader` to MSL or SPIR-V, `xcrun metal -c`
(MSL to AIR, which also optimizes, so it is not the same work), `naga` (WGSL to SPIR-V), `glslangValidator` (GLSL
to SPIR-V, two calls for the two files of `pbr`; HLSL to SPIR-V, one call per entry point), `slangc` (one call
per target), and for rust-gpu the `builder` process that runs cargo and rustc with the rust-gpu backend on the
shader crate after its source is touched (spirv-std and glam already built, as in an edit-compile loop). Tokens: o200k_base,
without comments and blank lines (`tokens.cjs`); lines without comments and blank lines.

Tokens and lines of rust-gpu count the shader's `.rs` file, not the crate's `Cargo.toml`. The Rust shaders are
plain safe Rust where rust-gpu allows it (slices for buffers, so indexing is bounds-checked as Rust does).

Fledge generates the MSL a person would write, so it runs as fast as the hand-written shader. Going through
SPIR-V makes `blur` take twice as long and `mandel` half again as long: naga puts a counter on every loop that it cannot prove ends
(`force_loop_bounding`), and SPIRV-Cross keeps it; glslang does not. HLSL needs fewer tokens in `pbr` and
`mandel` because a `cbuffer`'s fields are global names; WGSL needs the most, mostly for `vec3<f32>` and the
`@group(0) @binding(n) var<...>` line of every resource.

Apple M3 Ultra, macOS 15.6, naga 31 (`naga-cli`), glslang 16.6, SPIRV-Cross from Homebrew, 2026-12-18, load 24 to 28
(other agents), 5 runs (median; bench.py has no --min), measured again after all merges.
### GPU time, ms

<!-- chart: shaders-gpu-time unit=" ms" title="shaders: GPU time, ms" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 27.8" -->
![shaders: GPU time, ms](../charts/shaders-gpu-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **0.338** | 🔴 0.663 | 🟢 **0.338** | 🔴 0.654 | 🟢 **0.338** | 🟢 **0.339** |
| mandel | 🟢 **0.343** | 🔴 0.484 | 🟢 **0.343** | 🔴 0.482 | 🟢 **0.339** | 🟢 **0.343** |
| pbr | 0.0558 | 0.0562 | 0.056 | 0.0561 | 0.056 | 0.0561 |
| reduce | 🔴 0.153 | 🔴 0.155 | 🟢 **0.147** | 🟢 **0.149** | 🟢 **0.145** | 🔴 0.153 |
| particles | 0.379 | 0.378 | 0.378 | 0.38 | 0.382 | 0.379 |

### compile time, ms

<!-- chart: shaders-compile-time unit=" ms" title="shaders: compile time, ms" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 27.8" -->
![shaders: compile time, ms](../charts/shaders-compile-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|---:|
| blur | 7.5 | 8.9 | 🔴 114.4 | 🟢 **4.7** | 72.7 | 24.3 |
| mandel | 6.5 | 7.4 | 39.1 | 🟢 **4.6** | 🔴 68.6 | 21.1 |
| pbr | 8.2 | 6.7 | 34.5 | 🟢 **5.0** | 🔴 139.3 | 43.6 |
| reduce | 8.8 | 8.8 | 49.6 | 🟢 **6.3** | 🔴 76.3 | 24.8 |
| particles | 🟢 **8.5** | 🟢 **8.6** | 40.4 | 8.9 | 🔴 92.2 | 24.3 |

### source, tokens (o200k_base)

<!-- chart: shaders-tokens unit="" title="shaders: source, tokens (o200k_base)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 27.8" -->
![shaders: source, tokens (o200k_base)](../charts/shaders-tokens.svg)

| | fledge | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|
| blur | 🟢 **211** | 257 | 🔴 283 | 260 | 259 |
| mandel | 🟢 **210** | 237 | 🔴 277 | 244 | 219 |
| pbr | 🟢 **690** | 🔴 758 | 🔴 771 | 692 | 🟢 **671** |
| reduce | 🟢 **105** | 134 | 🔴 172 | 145 | 126 |
| particles | 🟢 **167** | 204 | 🔴 227 | 191 | 180 |

### source, lines

<!-- chart: shaders-lines unit="" title="shaders: source, lines" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 27.8" -->
![shaders: source, lines](../charts/shaders-lines.svg)

| | fledge | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|
| blur | 🟢 **23** | 26 | 25 | 26 | 🔴 27 |
| mandel | 🟢 **21** | 22 | 23 | 🔴 24 | 🟢 **21** |
| pbr | 53 | 53 | 53 | 52 | 52 |
| reduce | 🟢 **18** | 🟢 **18** | 19 | 🔴 23 | 🟢 **18** |
| particles | 🟢 **27** | 30 | 29 | 🔴 31 | 28 |

### MSL given to Metal, KB

<!-- chart: shaders-msl-size unit=" KB" title="shaders: MSL given to Metal, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 27.8" -->
![shaders: MSL given to Metal, KB](../charts/shaders-msl-size.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **0.9** | 🔴 1.7 | 🟢 **0.9** | 1.6 | 1.2 | 1.4 |
| mandel | 🟢 **0.7** | 🔴 1.4 | 🟢 **0.7** | 🔴 1.4 | 1.3 | 1.1 |
| pbr | 🟢 **1.9** | 🔴 3.6 | 🟢 **1.9** | 3.0 | 2.9 | 2.5 |
| reduce | 🟢 **0.5** | 🔴 0.9 | 🟢 **0.5** | 🔴 0.9 | 0.6 | 0.8 |
| particles | 🟢 **0.7** | 0.9 | 0.8 | 0.9 | 🔴 1.1 | 🔴 1.1 |

### SPIR-V, KB

<!-- chart: shaders-spirv-size unit=" KB" title="shaders: SPIR-V, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-18, load 27.8" -->
![shaders: SPIR-V, KB](../charts/shaders-spirv-size.svg)

| | fledge via SPIR-V | wgsl | glsl | hlsl |
|---|---:|---:|---:|---:|
| blur | 🔴 3.5 | 3.0 | 2.9 | 🟢 **2.5** |
| mandel | 🔴 3.3 | 3.1 | 2.9 | 🟢 **2.4** |
| pbr | 5.5 | 🟢 **3.9** | 🔴 6.6 | 🟢 **4.0** |
| reduce | 🔴 2.0 | 🔴 2.0 | 1.8 | 🟢 **1.6** |
| particles | 🟢 **2.1** | 🟢 **2.1** | 🔴 2.9 | 2.4 |
