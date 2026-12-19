# PERF-09

SSE2 Paeth uses widened 16-bit lanes, sign-based absolute values, comparison masks preserving left/above/corner tie priority, and unsigned packing. Scalar fallback and remainder retained. No SSSE3 requirement. Compression and benchmark unchanged. Tests and measurements deferred.
