# PERF-24

Existing walk already uses d_type where available and lstat for unknown types; preserve that behavior. Hoist path separator/prefix calculation per directory, allocate exact path size, replace two strcmp calls with short-circuit dot checks in list and walk. Guard path allocation failure (existing partial-result behavior remains; explicit failure propagation needed). No benchmark changes. Tests and measurements deferred.
