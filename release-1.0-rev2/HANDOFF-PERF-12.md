# PERF-12

Preallocate exact capture group array initialized to empty strings; fill only nonempty matched spans. Avoid parsing replacement template when no dollar substitution is present. Existing capture semantics and benchmark workload unchanged. Tests and measurements deferred; no speedup claimed.
