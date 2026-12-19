# PERF-13

Use bulk memcpy for capture positions when long and int64_t have equal width; retain widening loop on LLP64. Mode 1 boolean search returns without storing positions (std/regex.fdg is_match never calls take). Existing compiled pattern cache and Pike buffers already reused. Internal mode 1 take behavior changes; audit other callers before acceptance. Tests and measurements deferred.
