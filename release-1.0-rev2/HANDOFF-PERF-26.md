# PERF-26

Walk paths use thread-local nonmoving blocks, normally 16 KiB, with larger blocks for oversized paths. Clear blocks at next walk, preserving fdg_fs_item pointer lifetime. Remove per-path frees; fix fs_items capacity publication after successful realloc. No fixed path size limit introduced. Directory paths now remain until next walk too, so peak bytes may increase in directory-heavy trees; partial-result behavior and thread-exit cleanup remain unresolved. Tests and measurements deferred.
