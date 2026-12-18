# PERF-18

Replace substring allocation for null/true/false recognition with bounds-guarded byte comparisons. Preserve token consumption and errors. This targets JSON reading, not JSON Write directly. No benchmark changes. Tests and measurements deferred.
