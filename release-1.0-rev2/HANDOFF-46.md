# Rev2 handoff 46 — worker VM checkpoints

Spawn closure enables and resets VM TLS profiling, stores completed checkpoint count in task-owned record before publication. Session-filtered C API for completed tasks. No fixed caps. No parent stack pointers. Native/AOT paths may not emit VM checkpoints. Worker function event tracing, structured groups and nested timing remain pending. Verify runtime.c linkage to VM symbols for standalone native builds; tests deferred. All work on rev2.
