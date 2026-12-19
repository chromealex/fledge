# PERF-22

Return existing interned tn_bytes entries directly for NULL, empty and one-byte C strings. No strlen or allocation for these cases; longer strings retain original copy path. Existing C NUL termination contract unchanged. Tests and measurements deferred.
