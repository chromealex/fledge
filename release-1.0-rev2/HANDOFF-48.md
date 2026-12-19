# Rev2 handoff 48 — worker call stack

Optional VM event hook installed once by embedding; spawn workers collect dynamic frames and completed function intervals with inclusive/exclusive time, task-owned completed storage and session-filtered copy API. Failed/unbalanced traces discarded. No direct VM linkage or fixed cap. Currently enabled for all profiled spawn tasks, not separately trace-gated. Retention follows task registry; explicit reclamation of event buffers, structured group tracing and unified export pending. Tests deferred. All work on rev2.
