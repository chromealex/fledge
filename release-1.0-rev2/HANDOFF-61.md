# Rev2 handoff 61

Map each direct call argument to all discovered parameter roots using local alias closure. Propagate write effects through all roots with existing reverse-edge worklist; deterministic sorted roots. Diagnostic only: aggregate storage, returned aliases, indirect calls and match bindings remain incomplete; may_escape stays true. No arena lowering changes, tests or measured speedup. All work on rev2.
