# Rev2 handoff 08 — CI activation

Found that ci.yml only triggered on main and claude/**, so rev2 pushes were not tested. Added rev2 trigger and explicit Rust embedding and Python release-evidence unit tests; full shell suite still runs even if a unit test fails. Existing four-platform matrix retained. CI results pending.

Reclamation audit: M::fun returns raw-pointer-derived references, VM uses a separate code table, worker callbacks use RUNNING and runtime error handling uses tn_catch. No demonstrated quiescence/literal ownership contract; epoch reclamation not implemented to avoid introducing UAF. Next: inspect worker completion and longjmp paths, define lifetime of code/literals and test before reclamation. No stage complete; no sanitizer result claimed.
