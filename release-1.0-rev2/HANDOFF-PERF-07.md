# PERF-07

Vectorize PNG Average filter using NEON unsigned halving add and SSE2 rounded average corrected by parity. Scalar remainder and fallback. First pixel and first-row special filters unchanged. No change to compression or workload. Tests, byte parity and timing deferred.
