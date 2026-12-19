# PERF-38

Sort directory entry tables of up to 16 entries with typed insertion sort, skipping unnecessary writes for already ordered entries. Larger tables retain qsort and the same strcmp ordering. Threshold is a heuristic, not a directory size limit. PERF-37 deferred. Tests and measurements deferred; threshold needs benchmarking.
