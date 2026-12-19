# PERF-06

Add NEON and SSE2 16-byte wrapping subtraction for PNG Sub and Up filter tails, scalar fallback and scalar remainder. First pixel, filter scoring, selection, compression and benchmark workload unchanged. Compile-time feature guards only; no unsupported ISA dispatch. Tests and measurements deferred; bit-exact parity not yet verified.
