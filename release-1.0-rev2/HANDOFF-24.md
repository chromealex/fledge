# Rev2 handoff 24 — unified resource policy

Versioned C ABI struct and setter combines stack, input/output, fuel, timeout, allocation and worker denial. Invalid version/worker flag rejected before changes. Idle-only contract; not an atomic transaction with concurrent setters or calls. Existing capability grants remain separate. No security boundary claim. Tests not run. Next priority CI compilation, regression tests and cleanup audit rather than new features.
