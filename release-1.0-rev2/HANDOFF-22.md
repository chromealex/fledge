# Rev2 handoff 22 — worker denial

Added TLS deny policy in tn_conc before op 0/1/3 (parallel for/lines/spawn), diagnostic 221, atomic per-program setting and swap/restore around embedded call. Default allows existing behavior. This is a binary denial policy, not numeric thread budget or shared worker accounting. Native/host threads and already-running workers are outside scope. Tests not run; verify all concurrency entry points, add denial/recovery tests and audit worker lifecycle before shared budgets. All changes on rev2.
