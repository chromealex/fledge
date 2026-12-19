# Rev2 handoff 42 — profiling sessions

Unique numeric session per profiled embedding execution, TLS propagation to spawn and structured group helpers, restore previous context. Task registry filters by session; public fledge_profile_tasks returns last execution's tasks, including running state. No raw program pointers retained by tasks. No fixed caps; ID exhaustion disables session query. Existing task retention applies. Physical thread IDs, older session queries, parent propagation through helpers and multi-thread function timing pending. Tests deferred. All work on rev2.
