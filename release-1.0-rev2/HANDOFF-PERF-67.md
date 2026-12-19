# PERF-67

Pure Fledge: scan slash offsets in _make_dirs and construct each directory prefix directly, avoiding split array and component strings. Preserve mkdir and capability checks per prefix, including repeated and trailing separators. Prefix slices and concatenations remain; performance needs measurement. No C changes. Tests deferred.
