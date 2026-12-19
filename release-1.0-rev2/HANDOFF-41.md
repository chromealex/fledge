# Rev2 handoff 41 — task registry foundation

Profiled spawn tasks receive monotonic runtime-wide IDs under task mutex, parent task ID via TLS, elapsed guarded closure time and state. Internal tn_task_profiles copies records under mutex; running counters are not read before publication. No fixed registry cap. IDs are not OS thread IDs; structured helper parent propagation and per-program ownership/public API pending. Registry follows existing task retention; no new lifetime guarantee. Tests deferred. All work on rev2.
