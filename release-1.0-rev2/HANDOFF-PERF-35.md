# PERF-35 / PERF-36

Compute root path length once and propagate already-known child path lengths in directory records to recursive walk calls. Avoid rescanning parent paths with strlen at every recursive entry. Internal signature only; public ABI unchanged. Tradeoff: larger entry records and inline stack table. File name lengths still require strlen; result lengths not exported yet. Tests and measurements deferred.
