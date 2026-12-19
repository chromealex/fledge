# Rev2 handoff 29 — dynamic host registry

Removed arbitrary 4096 binding limit at user request. Retain slice representability and null-pointer validation, fallible initial reservations, hash-set duplicate detection instead of quadratic scanning. No configured registry count cap. Other compiler/platform limits and allocation failures remain possible. Tests deferred. Supersedes the count limit in HANDOFF-27. All work on rev2.
