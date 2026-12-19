# Rev2 handoff 03 — concurrent stack budget

Stage 04/05/07 partial. All changes on rev2. Replaced Program.room with AtomicUsize, relaxed load at call entry and relaxed store from shared reference in fledge_set_stack. Avoids creating an exclusive Rust reference to a concurrently used Program; clamps u64 to usize on narrower targets. Added four-thread regression test (4000 updates). C header documents snapshot semantics and requires host quiescence before free. No ABI layout change to public value structs.

Validation pending: cargo test --lib ffi_safety_tests, full tests/run.sh, sanitizer checks. Not executed here. Concurrent destruction is not implemented; caller must stop/join users before freeing. Borrowed result lifetime and reload/call synchronization still require audit. No stage marked complete. Next: review all Rust callback callers, add binary string round-trip and reload/call tests, investigate owned result API and CI sanitizer support.
