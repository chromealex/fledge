# Rev2 handoff 11 — lock integrity

Stage 09 partial. Validate SHA-256 syntax before cache path derivation or ensure, require lock version 1, reject duplicate package IDs and root/dependency aliases, reject dangling graph references. Added hash syntax unit test. Cache naming remains compatible (32 hex prefix), and existing content verification in ensure remains. Tests not executed. Atomic cache publication, compiler-side cache verification, strict TOML duplicate fields and offline lock behavior remain pending. All work on rev2.
