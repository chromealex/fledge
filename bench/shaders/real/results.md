Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 28 to 28; GPU time: best of 1 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 28 to 28" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| tonemap 1080p | 0.0894 | 0.088 | 0.0889 | – |
| tonemap 4K | 0.314 | 0.321 | 0.314 | – |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 28 to 28" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| tonemap | 🔴 22.7 | 🔴 22.7 | 🟢 **19.9** | – |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 28 to 28" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| tonemap | 🟢 **1036** | 🔴 1423 | – |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 28 to 28" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| tonemap | 🟢 **84** | 🔴 115 | – |
