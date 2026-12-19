# PERF-08

NEON Paeth processes 16 bytes with widened signed 16-bit distances, preserving left/above/corner tie priority. Scalar fallback and tail, including x86 for now. No filter scoring, compression or workload changes. Tests and measurements deferred.
