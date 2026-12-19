# PERF-66

Pure Fledge: replace split(name, "/") in _safe with byte-index component scanning, rejecting exactly two-dot components including the final component. Preserve existing empty, absolute, backslash and colon rejection. No temporary component array or substrings. Existing extraction symlink concerns are not addressed. Tests and measurements deferred.
