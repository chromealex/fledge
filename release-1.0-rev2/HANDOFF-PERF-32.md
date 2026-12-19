# PERF-32

Retain one ordinary 16 KiB path block between walks, reset its cursor and free all other blocks, including oversized blocks. Avoid one allocation/free pair on repeated small walks without retaining peak tree memory. This is a cache policy, not a path or entry limit. PERF-27–31 deferred per user direction. Thread-exit cleanup remains pending; tests and measurements deferred.
