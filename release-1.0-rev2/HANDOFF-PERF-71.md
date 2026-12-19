# PERF-71

Pure Fledge: reuse input lengths in compress/decompress and cache data field and length in write. Avoid redundant source-level computations; compiler may already eliminate some, so performance benefit is unverified. No C changes. Compiler-wide array optimization deferred. Tests and measurements deferred.
