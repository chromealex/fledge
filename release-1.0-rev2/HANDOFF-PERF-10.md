# PERF-10

Vectorize absolute signed residual sum with NEON pairwise widening and SSE2 SAD, preserving magnitude 128 for -128. Use 64-bit totals to avoid signed score overflow; ordinary non-overflowing scores and first-winner tie policy unchanged. Scalar fallback and tail. No benchmark or compression setting changes. Tests and measurements deferred.
