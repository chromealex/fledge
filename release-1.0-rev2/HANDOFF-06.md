# Rev2 handoff 06 — hot reload publication

Stage 04/05/07 partial. Audited interp::Program atomic function and bytecode tables and retained old Fun allocations. In src/embed.rs, hold shape mutex across install/native publication and shape replacement; reject missing native symbol with diagnostic instead of indexing panic. New lookup cannot enter during publication. Existing in-flight calls still use per-function publication, not a transactional whole-program snapshot. Added regression for new function, changed function and failed reload preserving previous program.

Tests not executed. Run cargo test --lib ffi_safety_tests, full tests/run.sh, concurrent reload stress and sanitizer runs. Remaining: old code retained until program destruction (memory growth), mixed generations during active calls, paired atomic table consistency, raw handle lifetime, stack budget bounds. Do not claim complete reload safety. All changes on rev2.
