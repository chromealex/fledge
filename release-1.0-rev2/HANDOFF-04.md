# Rev2 handoff 04 — owned FFI strings

Stage 04/07 partial. Added fledge_copy_string and fledge_free_string in src/embed.rs and declarations in include/fledge.h. Copies explicit-length FLEDGE_STR into independent boxed byte storage with trailing NUL; preserves embedded NUL, rejects malformed metadata, handles reserve failure. Host must keep source valid during copy, synchronize with call/free, and free exactly once with original length. New additive C ABI symbols; no existing struct layout changes. Two regression tests cover binary bytes after source destruction and invalid/empty metadata.

Tests not executed. Run cargo test --lib ffi_safety_tests, C ABI integration and full tests/run.sh. API is proposed pending acceptance; do not mark stage complete. Copy is not atomic with fledge_call and does not solve concurrent destruction or stale raw pointers. Next: atomic owned-call API or host synchronization design, reload audit and sanitizer CI. All work on rev2.
