# PERF-15

Patterns with only group zero reuse pike2 for both capture and noncapture searches; skip redundant pikeall allocation. Patterns with explicit captures unchanged. Both workspaces are per cached pattern and thread, searches sequential. Zero-initialized unused workspace remains safe to free. Tests and measurements deferred; no capture benchmark speedup claimed.
