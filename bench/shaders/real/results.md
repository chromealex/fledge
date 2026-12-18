Measured on Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19; GPU time: best of 3 runs of the median of 30 dispatches or draws; compile time: best of 10.

### GPU time, ms

<!-- chart: real-shaders-gpu-time unit=" ms" title="GPU time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| deferred 1080p | 🟢 **0.165** | 🔴 0.172 | 🔴 0.173 | 🟢 **0.167** |
| deferred 4K | 0.614 | 0.608 | 0.61 | 0.612 |
| ssao 1080p | 1.12 | 1.12 | 1.12 | – |
| ssao 4K | 6.09 | 6.07 | 6.08 | – |
| shadow 1080p | 0.255 | 0.249 | 0.254 | – |
| shadow 4K | 0.784 | 0.784 | 0.784 | – |
| gltf_pbr 1080p | 0.231 | 🔴 0.239 | 🟢 **0.224** | – |
| gltf_pbr 4K | 0.785 | 0.792 | 0.794 | – |
| cas 1080p | 0.0988 | 0.0973 | 0.0965 | 0.0987 |
| cas 4K | 0.346 | 0.348 | 0.348 | 0.343 |
| easu 1080p | 🔴 0.259 | 0.236 | 🟢 **0.193** | – |
| easu 4K | 🔴 0.735 | 🔴 0.747 | 🟢 **0.606** | – |
| rcas 1080p | 🔴 0.0998 | 🟢 **0.0966** | 🟢 **0.0962** | – |
| rcas 4K | 0.354 | 0.361 | 0.358 | – |
| bloom_down 1080p | 🔴 0.0984 | 0.0908 | 🟢 **0.077** | – |
| bloom_down 4K | 🟢 **0.229** | 🔴 0.245 | 🟢 **0.233** | – |
| bloom_up 1080p | 🔴 0.18 | 🔴 0.182 | 🟢 **0.144** | – |
| bloom_up 4K | 0.485 | 0.49 | 0.484 | – |
| tonemap 1080p | 0.0902 | 0.0895 | 0.0895 | – |
| tonemap 4K | 0.286 | 0.286 | 0.286 | – |
| taa 1080p | 0.226 | 0.225 | 0.229 | – |
| taa 4K | 0.824 | 0.822 | 0.836 | – |

### compile time, ms

<!-- chart: real-shaders-compile-time unit=" ms" title="compile time, ms" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19" -->
| | fledge | fledge via SPIR-V | original | hlsl |
|---|---:|---:|---:|---:|
| deferred | 🟢 **13.4** | 14.1 | 🔴 73.5 | 33.0 |
| ssao | 🟢 **13.9** | 15.5 | 🔴 76.4 | – |
| shadow | 🟢 **13.4** | 14.8 | 🔴 74.2 | – |
| gltf_pbr | 🟢 **15.8** | 16.5 | 🔴 72.8 | – |
| cas | 🟢 **13.0** | 13.5 | 78.9 | 🔴 118.8 |
| easu | 🟢 **13.8** | 15.2 | 🔴 83.8 | – |
| rcas | 🟢 **18.0** | 19.4 | 🔴 86.7 | – |
| bloom_down | 17.8 | 🔴 20.5 | 🟢 **16.7** | – |
| bloom_up | 🔴 22.5 | 🟢 **21.6** | 🟢 **21.0** | – |
| tonemap | 13.9 | 🔴 14.5 | 🟢 **12.2** | – |
| taa | 🔴 19.9 | 19.2 | 🟢 **16.5** | – |

### source, tokens (o200k_base)

<!-- chart: real-shaders-tokens unit="" title="source, tokens (o200k_base)" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| deferred | 🟢 **409** | 513 | 🔴 533 |
| ssao | 🟢 **415** | 🔴 565 | – |
| shadow | 🟢 **529** | 🔴 636 | – |
| gltf_pbr | 🟢 **1835** | 🔴 3319 | – |
| cas | 🟢 **690** | 🔴 4965 | 🔴 4873 |
| easu | 🟢 **2354** | 🔴 3516 | – |
| rcas | 🟢 **717** | 🔴 2078 | – |
| bloom_down | 🟢 **837** | 🔴 1072 | – |
| bloom_up | 🟢 **333** | 🔴 500 | – |
| tonemap | 🟢 **1036** | 🔴 1423 | – |
| taa | 🟢 **1835** | 🔴 2169 | – |

### source, lines

<!-- chart: real-shaders-lines unit="" title="source, lines" caption="Apple M3 Ultra, macOS 15.6, 2026-12-18, load 14 to 19" -->
| | fledge | original | hlsl |
|---|---:|---:|---:|
| deferred | 🟢 **43** | 🔴 61 | 🔴 62 |
| ssao | 🟢 **29** | 🔴 44 | – |
| shadow | 🟢 **41** | 🔴 66 | – |
| gltf_pbr | 🟢 **142** | 🔴 286 | – |
| cas | 🟢 **49** | 🔴 245 | 🔴 241 |
| easu | 🟢 **138** | 🔴 186 | – |
| rcas | 🟢 **46** | 🔴 111 | – |
| bloom_down | 🟢 **49** | 🔴 72 | – |
| bloom_up | 🟢 **24** | 🔴 31 | – |
| tonemap | 🟢 **84** | 🔴 115 | – |
| taa | 🟢 **121** | 🔴 137 | – |
