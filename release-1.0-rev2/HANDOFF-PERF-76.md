# PERF-76

Pure Fledge: dispatch skipped scalar tokens directly to existing string, bool_of, null and number readers rather than wrapping results in Value. Preserve validation and error reporting. String decoding and numeric conversion still occur; compiler may already eliminate unused wrappers. No C or benchmark changes. Tests and measurements deferred.
