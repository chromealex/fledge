# PERF-11

Guard signed-int PNG filter storage and output length arithmetic; release compressed buffer if final allocation fails. These are safety fixes, not a measured speed optimization. Existing valid representable workloads and compression settings unchanged. Fused filtering/scoring deferred. Tests deferred.
