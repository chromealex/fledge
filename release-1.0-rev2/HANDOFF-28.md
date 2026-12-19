# Rev2 handoff 28 — host call budget

Added per-program atomic callback limit, TLS admitted-attempt counter checked before argument conversion and native callback invocation, restore after execution and last-call usage API. Zero denies, UINT64_MAX effectively unlimited. Worker threads not covered; use worker denial for restricted programs. No per-tool costs, timeout inside native callback or external side-effect rollback. Existing policy v1 unchanged. Tests deferred. All work on rev2.
