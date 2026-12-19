# PERF-65

Pure Fledge change in std/zip.fdg: _read obtains size directly from zip_stat_index instead of constructing Entry and converting name on every successful read. Name lookup deferred to error paths. Public _entry and list unchanged. Existing size conversion and read semantics retained. No C changes. Tests and measurements deferred.
