# Rev2 handoff 44 — chronological function trace

Optional trace mode in addition to profiling captures completed function intervals, sorted by start and descending duration, exports Chrome Trace complete X events with fractional microseconds. Dynamic vector, no fixed cap; reservation failure discards trace. Failed/unbalanced execution discards trace. Calling thread only, synthetic pid/tid 1; task timeline not merged yet. Viewer/schema and runtime tests deferred. All work on rev2.
