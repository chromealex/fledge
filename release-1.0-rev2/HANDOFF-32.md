# Rev2 handoff 32 — independent profiling

Opt-in TLS counters for bytecode dispatch/tree checkpoints, admitted allocation requests and print bytes regardless of finite budgets. Saturating counters, coherent separate versioned snapshot, disabled by default, no new caps. Counts checkpoint attempts (including rejected dispatch), not exact source instructions; allocation/print requests not actual RSS or successful I/O. Calling thread only. Tests and overhead measurement deferred. All work on rev2.
