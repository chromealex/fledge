Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 26; GPU time: best of 1 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 26" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| gltf_pbr 1080p | 0.248 | 0.249 | 0.25 | – |
| gltf_pbr 4K | 0.834 | 0.83 | 0.848 | – |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 26" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| gltf_pbr | 🟢 **9.1** | 16.7 | 🔴 76.1 | – |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 26" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| gltf_pbr | 🟢 **1835** | 🔴 3319 | – |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 26" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| gltf_pbr | 🟢 **142** | 🔴 286 | – |
