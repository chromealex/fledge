# Rev2 handoff 62

Add returned flag to parameter summaries; walk non-plain return expressions and attribute discovered parameter roots through local aliases and aggregate expression parts. Existing call propagation conservatively propagates returned flags even when result is discarded, so not an exact return summary. Unknown provenance and match/indirect call coverage remain incomplete. may_escape remains true. Diagnostic only; no arena lowering or measured improvement. Tests deferred.
