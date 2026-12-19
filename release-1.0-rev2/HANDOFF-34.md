# Rev2 handoff 34 — hierarchical timing

Optional C VM and Rust function entry/exit events feed a dynamic Rust stack with monotonic timestamps and child duration. Per-slot completed calls, inclusive and exclusive nanoseconds, saturating counters, C snapshot API. Discard timing on runtime error, unbalanced stack or frame reservation failure. No new fixed limits. Calling thread only; timings include instrumentation overhead, no graph or flame export yet. Tests deferred; audit caught errors and all entry/exit paths before trusting results. All work on rev2.
