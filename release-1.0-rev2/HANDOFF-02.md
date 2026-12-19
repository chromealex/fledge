# Rev2 handoff 02 — FFI safety

Stage 04/07 partial. Audited src/embed.rs, src/own.rs and include/fledge.h on main. Isolated branch claude/rev2-ffi-safety.

Changes: use Vec<u8> for returned and callback argument strings (explicit trailing NUL, preserve embedded NUL without violating CString invariant); reject malformed string lengths, positive length with null pointer, negative argument count, positive argument count with null pointer, oversized slice metadata; accept nullable callback via Option<HostFn> and reject None. C ABI signature remains pointer-compatible; Rust callers of fledge_host must pass Some(callback). Three unit tests added. No runtime arena changes.

Validation pending: cargo test --lib ffi_safety_tests, full tests/run.sh, C ABI integration tests including embedded NUL round-trip, sanitizer runs. Tests not executed here. Audit remaining Rust callers for signature compatibility before merge. Raw non-null pointers still require caller-valid memory, alignment and lifetime; no arbitrary pointer validation is possible. Concurrent free/set_stack and reload/call lifetime contracts require further audit. Do not merge until green. No release stage marked complete.
