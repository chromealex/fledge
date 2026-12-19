# Rev2 handoff 63

Initialize escape diagnostics from checked parameter types: plain values except raw pointers have no language-managed arena reference. Existing propagation may conservatively mark them escaping. No lowering changes: this does not prove that a function cannot allocate and retain new references elsewhere. CSV memory target remains open. Tests and measurements deferred.
