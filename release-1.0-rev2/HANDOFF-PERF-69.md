# PERF-69

Pure Fledge: factor _read_with_stat and allocate one metadata scratch array per read_all/extract invocation rather than per file. Single read retains existing wrapper. No change to data buffers, capability checks or error handling. Verify libzip output initialization and compiler acceptance. Tests and measurements deferred.
