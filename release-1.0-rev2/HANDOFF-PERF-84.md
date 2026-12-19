# PERF-84

Pure Fledge: distinguish fields requiring surrounding quotes from fields requiring doubled quote escapes. Avoid replace for comma/newline/CR fields without quote bytes. Fields containing quotes still use existing replace; scanning to first quote may cost more than the previous early exit. Output semantics unchanged by design. Tests and measurements deferred. No C or benchmark changes.
