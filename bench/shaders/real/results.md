Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22; GPU time: best of 1 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| shadow 1080p | 🟢 **0.255** | 0.267 | 🔴 0.283 | – |
| shadow 4K | 0.823 | 0.821 | 0.82 | – |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| shadow | 🟢 **18.4** | 20.0 | 🔴 82.3 | – |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| shadow | 🟢 **529** | 🔴 636 | – |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 21 to 22" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| shadow | 🟢 **41** | 🔴 66 | – |
