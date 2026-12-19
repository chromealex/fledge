# PERF-63

Use inline 64-pointer table for fs.list with dynamic heap spill, checked growth and cleanup on allocation failure. Per-name strdup remains (PERF-62 deferred). Existing output buffer failure handling remains pending. Tests and measurements deferred.
