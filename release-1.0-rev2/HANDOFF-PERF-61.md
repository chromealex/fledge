# PERF-61

Add fdg_fs_kind and use it in exists/is_dir, avoiding five-element temporary arrays and metadata writes. Same stat and capability check, same symlink following behavior and boolean results. Full info unchanged. Platform backends PERF-49–54 deferred; acceptance pending. Tests and measurements deferred.
