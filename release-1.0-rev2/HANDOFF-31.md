# Rev2 handoff 31 — runtime telemetry

Added mutex-protected version 1 snapshot of last runtime execution: monotonic elapsed nanoseconds, runtime failure flag, admitted host calls and weighted cost, allocation and fuel consumption when finite budgets configured. Flags distinguish unmeasured counters. No snapshot before first execution. No new resource caps. Excludes argument/result conversion, worker accounting, print volume and detailed stop reason. Existing ABI unchanged. Tests deferred. All work on rev2.
