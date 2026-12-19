# Rev2 handoff 33 — function entry profiling

Opt-in per-slot saturating function entry counts, direct C VM calls and Rust M::call paths, caller-owned vector sized to existing runtime room, cleared TLS pointer after execution, coherent count snapshot and C copy API. No new fixed cap. Calling thread only. Counts attempted entries, not completed calls; slot names, timing, call graph and reload/version attribution pending. Tests deferred; audit all entry paths for double/missing counts. All work on rev2.
