# Rev2 handoff 37 — structured profile export

Added sampled Speedscope JSON from sorted full call paths, shared slot-qualified frames, exclusive nanosecond weights, sum as endValue, caller-buffer C API. Uses existing diagnostic JSON escaping. No fixed caps. Aggregated profile is not chronological; calling thread only. JSON schema validation and viewer acceptance deferred with tests. No separate Studio-specific schema yet. All work on rev2.
