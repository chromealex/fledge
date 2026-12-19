# PERF-64

Grow zlib output only when existing capacity is exhausted instead of whenever fewer than 4096 bytes remain. Avoid premature realloc on small streams and near-capacity outputs. Check growth overflow and input/guess representability. Tradeoff: a nearly full buffer may require an extra zlib iteration. Verify caller loop behavior and measure compression/decompression before acceptance. Tests deferred.
