# Rev2 handoff 47 — optional VM hooks

Remove direct VM symbol references from runtime.c task body. Optional atomic function pointer hooks installed once by embedding before execution, remain valid for worker lifetime. Standalone native runtime leaves hooks null and reports zero VM checkpoints. No new caps. Function-level worker tracing pending. Build/link verification and tests deferred. All work on rev2.
