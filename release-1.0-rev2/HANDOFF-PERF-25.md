# PERF-25

Use 64 inline directory entry records per recursive walk frame, spilling to dynamically growing heap storage for larger directories. No entry count limit. Typed comparator replaces pointer-array comparator for struct records. Growth arithmetic checked. Tradeoff: additional stack per recursive frame; deep traversal should be measured and eventually made iterative. Per-path allocations and existing partial-result behavior remain. Tests and measurements deferred.
