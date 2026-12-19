# Rev2 handoff 21 — allocation lifecycle

Moved ownership record creation before large raw allocation, array backing allocation, zero-fill allocation and small-to-large growth. Null pending owners and null backing pointers are ignored by cleanup. Added capacity multiplication bounds in growth. This addresses budget failure between allocation and registration on selected paths. No live/peak accounting implemented; no tests run. Remaining: other ownership paths, temporary buffers across longjmp, side arenas, worker lifetime, sanitizer and fault-injection tests. All work on rev2.
