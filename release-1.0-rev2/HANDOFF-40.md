# Rev2 handoff 40 — detached task counters

Spawn captures profiling enabled flag, task body collects allocation/print requests during guarded closure and stores counters in task-owned memory before completion publication. Reused workers disable counters after closure. Internal tn_task_profile reads completed task under mutex; caller must hold a valid task handle. No caller stack pointer, no automatic merge into program snapshot, no public embedding task enumeration yet. Result preparation/copy excluded. Tests deferred. All work on rev2.
