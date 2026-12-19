# Rev2 handoff 14 — lock publication

Stage 09 partial. Reject duplicate scalar/inline TOML keys and repeated non-array sections; preserve repeated package arrays. Added regression test. Lock writes now use exclusively created sibling temp file, write_all, sync_all, close, rename and cleanup; no explicit deletion of previous lock. No directory fsync or concurrent writer CAS; platform replacement behavior needs CI verification. Tests not run. Remaining: malformed TOML syntax, corrupt transitive integration tests, offline reproducibility and cache TOCTOU. All work on rev2.
