Measured on Apple M3 Ultra, macOS 15.6, 2026-12-19, load 33; GPU time: best of 3 runs of the median of 30 dispatches or draws; compile time: best of 10.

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

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-19, load 33" -->
| | fledge | original | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|
| deferred | 🟢 **401** | 513 | 533 | 🟢 **409** | 🔴 588 |
| ssao | 🟢 **409** | 565 | – | 445 | 🔴 706 |
| shadow | 🟢 **508** | 636 | – | 🟢 **507** | 🔴 736 |
| gltf_pbr | 🟢 **1722** | 🔴 3319 | – | 🟢 **1681** | 2287 |
| cas | 🟢 **615** | 🔴 4965 | 🔴 4873 | 636 | 751 |
| easu | 🟢 **2221** | 🔴 3516 | – | 2294 | 🟢 **2245** |
| rcas | 🟢 **624** | 🔴 2078 | – | 🟢 **629** | 756 |
| bloom_down | 702 | 🔴 1072 | – | 🟢 **642** | 803 |
| bloom_up | 🟢 **308** | 🔴 500 | – | 343 | 412 |
| tonemap | 🟢 **978** | 🔴 1423 | – | 🟢 **954** | 1192 |
| taa | 🟢 **1730** | 🔴 2169 | – | 🟢 **1780** | 🟢 **1765** |
| nbody | 🟢 **371** | 402 | 487 | 🟢 **363** | 🔴 522 |
| cloth | 🟢 **1008** | 🔴 1238 | – | 🟢 **978** | 1179 |
| scan | 🟢 **989** | 🔴 1329 | – | 1069 | 1266 |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-19, load 33" -->
| | fledge | original | hlsl | slang | rust-gpu |
|---|---:|---:|---:|---:|---:|
| deferred | 🟢 **43** | 🔴 61 | 🔴 62 | 🟢 **43** | 57 |
| ssao | 🟢 **27** | 🔴 44 | – | 35 | 🔴 45 |
| shadow | 🟢 **39** | 🔴 66 | – | 47 | 53 |
| gltf_pbr | 🟢 **140** | 🔴 286 | – | 145 | 168 |
| cas | 49 | 🔴 245 | 🔴 241 | 🟢 **45** | 56 |
| easu | 143 | 🔴 186 | – | 🟢 **128** | 🟢 **129** |
| rcas | 🟢 **46** | 🔴 111 | – | 50 | 58 |
| bloom_down | 47 | 🔴 72 | – | 🟢 **43** | 46 |
| bloom_up | 🟢 **24** | 🔴 31 | – | 28 | 27 |
| tonemap | 84 | 🔴 115 | – | 🟢 **77** | 90 |
| taa | 🟢 **120** | 🔴 137 | – | 128 | 🟢 **121** |
| nbody | 47 | 🔴 56 | 54 | 🟢 **41** | 🔴 56 |
| cloth | 98 | 🔴 112 | – | 🟢 **80** | 108 |
| scan | 🟢 **99** | 🔴 123 | – | 108 | 115 |
