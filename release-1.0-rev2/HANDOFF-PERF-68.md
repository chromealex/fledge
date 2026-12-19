# PERF-68

Pure Fledge: factor _entry_with_stat and reuse one eight-element metadata scratch array throughout list. Existing _entry remains compatible. zip_stat_index initializes its output on success; verify linked libzip contract and parity during acceptance. No C changes, no benchmark changes. Tests and measurements deferred.
