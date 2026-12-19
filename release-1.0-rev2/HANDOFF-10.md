# Rev2 handoff 10 — package tree integrity

Stage 09 partial. Added check_tree_paths to reject duplicate paths, case-lowercased collisions and file/directory conflicts before reading git blobs. Hardened cat-file batch parser: check child and writer status, object ID/type, size overflow, bounds, delimiters and trailing bytes. Added collision regression test. Unicode normalization and full filesystem-specific case folding remain unresolved; cache symlink races and lock integrity still pending. Tests not run. Run cargo test --lib rev2_package_safety_tests and full suite. All changes on rev2.
