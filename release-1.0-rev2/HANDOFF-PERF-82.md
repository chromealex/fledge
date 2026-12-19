# PERF-82

Pure Fledge: csv.line returns newline for zero fields and directly quotes a single field, preserving the special empty field representation. Avoid fragment arrays and join for these cases. Multi-field path unchanged. Tests and measurements deferred.
