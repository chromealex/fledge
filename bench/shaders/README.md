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

Fledge generates the MSL a person would write, so it runs as fast as the hand-written shader, and so do all the
other routes except WGSL: naga puts a counter on every WGSL loop that it cannot prove ends
(`force_loop_bounding`), and SPIRV-Cross keeps it, so `blur` takes twice as long and `mandel` 40% longer.
`fledge via SPIR-V` turns that counter off. Slang's own Metal output is 20% slower in
`blur` than its SPIR-V road; rust-gpu matches the hand-written MSL in GPU time, its bounds checks included.
Fledge needs the fewest tokens in every shader; Slang and HLSL come closest, as a `cbuffer`'s or a constant
buffer's fields are global names; WGSL needs many, mostly for `vec3<f32>` and the `@group(0) @binding(n) var<...>` line of every resource; Rust
needs the most, for the `#[spirv(...)]` attribute of every resource, `#[repr(C)]` structs, `use` lines and casts
to `usize` for indexing. Compile time: Fledge takes 3.7 to 4.3 ms to SPIR-V and 4.8 to 5.2 ms to MSL, naga 3.8 to 4.0 ms, slangc about 130 ms per target, and rust-gpu 0.5 to 2 s (cargo, rustc and the backend for one crate). Most of Fledge's time is starting the process: inside it, checking `pbr` takes 0.7 ms and writing its SPIR-V 0.4 ms, while naga only reads and writes WGSL.
SPIR-V: Fledge's WGSL puts a function that is called once into its caller and reads a uniform struct with one load, as Slang and spirv-opt do; naga keeps every WGSL function as a SPIR-V function. So `fledge via SPIR-V` is the smallest SPIR-V of every shader.

Apple M3 Ultra, macOS 15.6, naga 31.0.1 (`naga-cli`), glslang 16.6, SPIRV-Cross from Homebrew, slangc 2026.24.1,
rust-gpu 0.11.0 on nightly-2026-08-15, 2026-12-24 at revision `b5d280b6`, load 6 (services of macOS only), 5 runs
(median), every column interleaved in each run.

### GPU time, ms

<!-- chart: shaders-gpu-time unit=" ms" title="shaders: GPU time, ms" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 6.4" -->
![shaders: GPU time, ms](../charts/shaders-gpu-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **0.342** | 🟢 **0.346** | 🟢 **0.338** | 🔴 0.671 | 🟢 **0.344** | 🟢 **0.342** | 0.418 | 🟢 **0.345** | 🟢 **0.347** |
| mandel | 0.343 | 0.343 | 🟢 **0.342** | 🔴 0.49 | 🟢 **0.339** | 0.343 | 0.343 | 🟢 **0.332** | 0.344 |
| pbr | 0.0569 | 0.0565 | 0.0572 | 0.0571 | 0.0563 | 0.0571 | 0.0571 | 0.058 | 0.0573 |
| reduce | 0.156 | 0.155 | 🟢 **0.146** | 🔴 0.161 | 🔴 0.157 | 🟢 **0.149** | 🔴 0.157 | 0.153 | 🔴 0.16 |
| particles | 🟢 **0.377** | 🟢 **0.378** | 🟢 **0.376** | 🟢 **0.387** | 🟢 **0.384** | 🟢 **0.383** | 🔴 0.388 | 🟢 **0.386** | 🟢 **0.384** |

### compile time, ms

<!-- chart: shaders-compile-time unit=" ms" title="shaders: compile time, ms" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 6.4" -->
![shaders: compile time, ms](../charts/shaders-compile-time.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| blur | 4.8 | 🟢 **3.8** | 92.0 | 4.0 | 55.7 | 18.7 | 115.5 | 119.2 | 🔴 421.7 |
| mandel | 4.8 | 🟢 **3.7** | 25.7 | 🟢 **3.8** | 55.4 | 18.0 | 108.0 | 109.9 | 🔴 401.6 |
| pbr | 5.2 | 4.3 | 27.4 | 🟢 **4.0** | 113.7 | 35.9 | 123.0 | 126.4 | 🔴 426.4 |
| reduce | 4.9 | 🟢 **3.7** | 24.7 | 🟢 **3.8** | 56.2 | 18.0 | 104.9 | 106.9 | 🔴 399.6 |
| particles | 5.0 | 🟢 **3.9** | 25.1 | 🟢 **3.9** | 55.4 | 18.1 | 104.3 | 106.7 | 🔴 400.4 |

### source, tokens (o200k_base)

<!-- chart: shaders-tokens unit="" title="shaders: source, tokens (o200k_base)" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 6.4" -->
![shaders: source, tokens (o200k_base)](../charts/shaders-tokens.svg)

| | fledge | msl | wgsl | glsl | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **204** | 257 | 283 | 260 | 259 | 242 | 🔴 362 |
| mandel | 🟢 **191** | 237 | 277 | 244 | 219 | 229 | 🔴 326 |
| pbr | 🟢 **637** | 🔴 758 | 🔴 771 | 692 | 671 | 687 | 🔴 779 |
| reduce | 🟢 **104** | 134 | 172 | 145 | 126 | 127 | 🔴 223 |
| particles | 🟢 **163** | 204 | 227 | 191 | 180 | 187 | 🔴 274 |

### source, lines

<!-- chart: shaders-lines unit="" title="shaders: source, lines" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 6.4" -->
![shaders: source, lines](../charts/shaders-lines.svg)

| | fledge | msl | wgsl | glsl | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **23** | 26 | 25 | 26 | 27 | 28 | 🔴 32 |
| mandel | 🟢 **21** | 22 | 23 | 24 | 🟢 **21** | 24 | 🔴 28 |
| pbr | 🟢 **53** | 🟢 **53** | 🟢 **53** | 🟢 **52** | 🟢 **52** | 🔴 55 | 🔴 55 |
| reduce | 🟢 **18** | 🟢 **18** | 19 | 23 | 🟢 **18** | 20 | 🔴 27 |
| particles | 🟢 **27** | 30 | 29 | 31 | 28 | 30 | 🔴 36 |

### MSL given to Metal, KB

<!-- chart: shaders-msl-size unit=" KB" title="shaders: MSL given to Metal, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 6.4" -->
![shaders: MSL given to Metal, KB](../charts/shaders-msl-size.svg)

| | fledge | fledge via SPIR-V | msl | wgsl | glsl | hlsl | slang | slang via SPIR-V | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **0.9** | 1.2 | 🟢 **0.9** | 1.6 | 1.2 | 1.4 | 2.0 | 1.8 | 🔴 5.3 |
| mandel | 🟢 **0.7** | 1.0 | 🟢 **0.7** | 1.4 | 1.3 | 1.1 | 1.6 | 1.5 | 🔴 2.7 |
| pbr | 🟢 **1.9** | 2.8 | 🟢 **1.9** | 3.0 | 2.9 | 2.5 | 3.0 | 2.7 | 🔴 4.5 |
| reduce | 🟢 **0.5** | 0.7 | 🟢 **0.5** | 0.9 | 0.6 | 0.8 | 1.1 | 1.0 | 🔴 2.0 |
| particles | 🟢 **0.7** | 0.9 | 0.8 | 0.9 | 1.1 | 1.1 | 🔴 1.7 | 1.4 | 1.5 |

### SPIR-V, KB

<!-- chart: shaders-spirv-size unit=" KB" title="shaders: SPIR-V, KB" caption="Apple M3 Ultra, Darwin 24.6.0, 2026-12-24, load 6.4" -->
![shaders: SPIR-V, KB](../charts/shaders-spirv-size.svg)

| | fledge via SPIR-V | wgsl | glsl | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|---:|
| blur | 🟢 **2.4** | 3.0 | 2.9 | 2.5 | 2.5 | 🔴 4.0 |
| mandel | 🟢 **2.3** | 🔴 3.1 | 2.9 | 2.4 | 2.4 | 2.4 |
| pbr | 🟢 **3.4** | 3.9 | 🔴 6.6 | 4.0 | 3.6 | 5.4 |
| reduce | 🟢 **1.5** | 🔴 2.0 | 1.8 | 1.6 | 1.7 | 1.7 |
| particles | 🟢 **1.9** | 2.1 | 🔴 2.9 | 2.4 | 2.5 | 2.0 |
