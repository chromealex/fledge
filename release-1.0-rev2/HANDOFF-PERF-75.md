# PERF-75

Pure Fledge: skip traverses arrays and objects using existing reader helpers without allocating container maps or arrays or wrapping them in Value. Scalar validation still delegates to value, preserving numeric conversion and string decoding. Keys still decoded; scalar allocations and redundant whitespace checks remain. Verify reader state and malformed input parity during acceptance. No C or benchmark changes. Tests and measurements deferred.
