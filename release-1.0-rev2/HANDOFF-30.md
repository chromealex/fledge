# Rev2 handoff 30 — weighted host accounting

Added optional per-binding uint64 cost via separate compile API, default unit cost, zero allowed. Per-execution weighted budget and usage counter; both count and cost checks precede callback. Unlimited default, saturating usage, no fixed registry cap. Existing ABI unchanged. Costs copied and retained across reload. Calling thread only; no external billing or rollback. Tests deferred. All work on rev2.
