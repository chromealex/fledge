# PERF-72

Pure Fledge: fuse backslash (byte 92), colon and slash-component checks into one indexed pass in _safe, preserving empty/absolute and exact dot-dot rejection. Removes separate contains scans. Existing extraction symlink issues unchanged. Tests and measurements deferred.
