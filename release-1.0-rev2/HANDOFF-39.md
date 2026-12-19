# Rev2 handoff 39 — structured parallel groups

Group-owned allocation/print aggregates merged under queue lock. Helpers save and restore TLS counters even when helping unrelated groups; nested groups merge after users reach zero. Owner counts directly. Error groups merge completed helper requests before rethrow. No new fixed caps. Detached spawn, per-thread timings and VM/function events remain pending. Tests deferred. All work on rev2.
