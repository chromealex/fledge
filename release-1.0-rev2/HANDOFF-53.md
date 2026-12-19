# Rev2 handoff 53 — legacy parallel pool context

Legacy pool retains session context across job lifetime, propagates numeric session and parent into profiled helper parts, restores TLS after part. Releases context on joined completion or last helper after failed job; replacement occurs only after busy workers drain. No new fixed caps. Structured group function tracing, worker VM counters in pool and registry metadata reclamation remain pending. Tests deferred; audit pool scheduling and late helper wakeups before acceptance. All work on rev2.
