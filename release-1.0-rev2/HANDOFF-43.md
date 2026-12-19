# Rev2 handoff 43 — task timeline

Runtime-assigned worker IDs persist across reused spawn threads. Monotonic guarded closure start/end timestamps, session-filtered timeline snapshot under task mutex. Running tasks expose zero end; queued tasks may have zero start/thread. Existing task ABI unchanged. No fixed caps; uint64 identity exhaustion leaves zero. Structured pool lanes and chronological function events not yet included. Tests deferred. All work on rev2.
