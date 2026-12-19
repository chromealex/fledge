# Rev2 handoff 25 — print budget

TLS cumulative byte limit for tn_print, tn_put and tn_print_bool, charged before writes and locks. Atomic per-program setting, swap/restore, diagnostic 223, C API. Existing v1 policy ABI unchanged; configure print separately. Does not cover native output, stderr, worker threads or other direct writes. Tests deferred at user request. All work on rev2.
