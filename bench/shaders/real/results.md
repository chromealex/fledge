Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 22 to 23; GPU time: best of 1 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 22 to 23" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| taa 1080p | 0.246 | 0.246 | 0.25 | – |
| taa 4K | 0.871 | 0.868 | 0.885 | – |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 22 to 23" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| taa | 6.8 | 🔴 7.4 | 🟢 **5.9** | – |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 22 to 23" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| taa | 🟢 **1835** | 🔴 2169 | – |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 22 to 23" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| taa | 🟢 **121** | 🔴 137 | – |
