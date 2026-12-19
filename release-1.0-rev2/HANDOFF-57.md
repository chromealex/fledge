# Rev2 handoff 57

Add function-level scalar/reference store and unknown-call summaries, propagated over existing caller graph to a fixed point including recursion. Diagnostic foundation only; no arena lowering changes. Not yet per-parameter or alias-aware; builtin calls conservatively unknown. Expression match arm coverage and indirect calls need audit before using summaries for safety decisions. No benchmark improvement claimed. Tests deferred.
