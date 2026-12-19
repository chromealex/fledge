# PERF-45

Preallocate the result array using the count returned by _walk_all and fill by index instead of push. Avoid geometric array growth and copying. Verify long count/index compatibility in compiler acceptance. PERF-44 deferred: ordinary extern str returns still use NUL-terminated conversion; do not introduce a second FFI call merely to read length. Tests and measurements deferred.
