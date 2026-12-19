# PERF-80

Pure Fledge: preallocate exact-size fragment arrays in csv.line and csv.write using known input lengths. Preserve quoting, ordering and line endings. Avoid dynamic growth; initialization and indexed writes may offset savings. Tests and measurements deferred. No C or benchmark changes.
