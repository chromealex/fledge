Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19 to 19; GPU time: best of 1 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19 to 19" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| cloth 200x200 | 🔴 0.0259 | 🟢 **0.0133** | 🔴 0.026 | – |
| cloth 1000x1000 | 🟢 **0.259** | 🟢 **0.261** | 🔴 0.271 | – |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19 to 19" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| cloth | 15.5 | 🟢 **13.0** | 🔴 84.0 | – |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19 to 19" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| cloth | 🟢 **1101** | 🔴 1238 | – |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 19 to 19" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| cloth | 🟢 **100** | 🔴 112 | – |
