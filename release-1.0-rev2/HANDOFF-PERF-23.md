# PERF-23

Specialize empty and one-byte outbound C string copies, preserving separate writable storage and NUL termination. Literal zero-copy deferred because foreign code may mutate buffers; no ABI or ownership change. Tests and measurements deferred. No benchmark changes.
