# PERF-81

Pure Fledge: avoid empty trailing slices and fragment pushes when decoding quoted fields. Empty quoted fields still return an empty string. Preserve streaming retry logic and escape handling. CSV writer scan optimization deferred. No C or benchmark changes. Tests and measurements deferred.
