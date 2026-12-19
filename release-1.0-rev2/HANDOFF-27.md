# Rev2 handoff 27 — explicit host registry

Added fledge_compile_with_hosts with explicit grants and callback descriptor array, max 4096 entries, duplicate/name/header/null callback checks. Copies descriptors and preserves registry across reload. Callback/user pointers remain host-owned and must outlive program and workers. No global registry inheritance. Native callbacks remain trusted and outside resource enforcement. Tests deferred; header ordering and platform ABI need compilation verification. All work on rev2.
