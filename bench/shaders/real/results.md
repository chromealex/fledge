Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 25; GPU time: best of 1 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 25" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| rcas 1080p | 🔴 0.0995 | 🟢 **0.0812** | 🔴 0.098 | – |
| rcas 4K | 0.386 | 0.38 | 0.382 | – |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 25" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| rcas | 🟢 **5.5** | 6.2 | 🔴 81.9 | – |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 25" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| rcas | 🟢 **717** | 🔴 2078 | – |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 25 to 25" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| rcas | 🟢 **46** | 🔴 111 | – |
