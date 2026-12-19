# PERF-39

For directory tables larger than 16 entries, check adjacent entries using the existing strcmp ordering and skip qsort when already ordered. Stop checking at the first inversion. Small-table insertion sort unchanged. Unsorted inputs incur an additional prefix scan, so benefit depends on enumeration order and requires measurement. No benchmark or ABI changes. Tests deferred.
