# PERF-21

Outbound C string conversion already uses stored length, so no redundant strlen found there. Add empty-string fast path to tn_cstr_in, preserving caller-owned writable buffer. Fix scratch ring growth to publish capacity only after successful allocation, retaining old buffer on panic. No ABI changes or benchmark changes. Tests and measurements deferred. Existing ring slots are a reuse threshold, not an argument limit.
