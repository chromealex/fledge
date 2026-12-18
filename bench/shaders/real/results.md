Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22; GPU time: best of 1 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| scan 4M | 0.0501 | 🟢 **0.0403** | 🔴 0.0704 | – |
| scan 16M | 0.203 | 0.199 | 0.205 | – |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| scan | 🟢 **7.7** | 9.1 | 🔴 9.4 | – |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| scan | 🟢 **933** | 🔴 1329 | – |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| scan | 🟢 **94** | 🔴 123 | – |
