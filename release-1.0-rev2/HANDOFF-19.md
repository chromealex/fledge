# Rev2 handoff 19 — arena allocation budget

Added TLS cumulative aligned tn_alloc request budget and overflow guard, runtime diagnostic 220, atomic per-program setting and swap/restore around embedded execution. UINT64_MAX unlimited. Deliberately not enabled during argument conversion outside tn_catch. Does not cover direct malloc/realloc, side arenas, worker threads, Rust allocations, output or process RSS. Not a hard heap cap. Tests not run; allocation exhaustion/recovery and allocator coverage audit pending. All work on rev2.
