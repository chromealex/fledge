Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24; GPU time: best of 1 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| cas 1080p | 0.089 | 🟢 **0.0861** | 🔴 0.0986 | 🔴 0.0968 |
| cas 4K | 🔴 0.391 | 🟢 **0.382** | 🟢 **0.378** | 🟢 **0.382** |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| cas | 🟢 **6.2** | 6.7 | 90.5 | 🔴 119.4 |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| cas | 🟢 **690** | 🔴 4965 | 🔴 4873 |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| cas | 🟢 **49** | 🔴 245 | 🔴 241 |
