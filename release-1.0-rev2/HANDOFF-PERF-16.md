# PERF-16

Guard capture result buffer growth against size_t addition, doubling and byte-size overflow. Existing geometric growth and normal workloads unchanged. This is a safety fix, not a measured speed improvement. Pike state-copy optimization remains deferred. Tests deferred.
