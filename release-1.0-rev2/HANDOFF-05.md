# Rev2 handoff 05 — owned call results

Stage 04/07 partial. Added fledge_call_owned via shared call_impl in src/embed.rs; copies string result before arena release and before serialized runtime lock is dropped. Existing fledge_call behavior preserved. C declaration in include/fledge.h; free owned strings using fledge_free_string with original length. Non-string results unchanged. Allocation failure returns 1, clears result, releases arena and resets INSIDE. Regression test exercises binary string, later call and program destruction.

Tests not executed. Run cargo test --lib ffi_safety_tests and full tests/run.sh; verify C integration and sanitizers. New API proposed pending acceptance. Program must remain alive during calls; concurrent destruction remains host responsibility. Reload synchronization not changed. Next: audit reload and CI sanitizer support. All work on rev2.
