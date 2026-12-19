# PERF-74

Pure Fledge: skip empty literal fragments in the escaped-string decoder, including leading, adjacent and trailing escapes. Preserve escape decoding, error positions and join order. Avoid unnecessary slice and push operations; initial empty array may have different allocation behavior. Tests and measurements deferred.
