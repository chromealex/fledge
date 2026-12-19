# PERF-70

Pure Fledge: preallocate list result with known entry count and assign by index; handle negative count explicitly. read_all retains push because directories are skipped. Verify array(long, Entry) compiler support and initialization cost; no measured improvement yet. Tests deferred.
