Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24; GPU time: best of 1 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| ssao 1080p | 1.13 | 1.14 | 1.14 | – |
| ssao 4K | 6.18 | 6.19 | 6.27 | – |
| nbody 16K | 🟢 **0.555** | 🟢 **0.556** | 🔴 0.58 | 🟢 **0.552** |
| nbody 64K | 5.1 | 5.1 | 5.1 | 5.1 |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| ssao | 🟢 **6.3** | 7.2 | 🔴 63.8 | – |
| nbody | 🟢 **6.2** | 7.1 | 🔴 66.9 | 24.7 |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| ssao | 🟢 **415** | 🔴 565 | – |
| nbody | 🟢 **380** | 402 | 🔴 487 |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 23 to 24" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| ssao | 🟢 **29** | 🔴 44 | – |
| nbody | 🟢 **48** | 🔴 56 | 54 |
