# Rev2 handoff 60

Flow-insensitive union of parameter roots through local declarations and assignments, iterated to fixed point. Direct field/index writes now attribute effects to all discovered parameter roots. Diagnostic only; call argument alias propagation, aggregate contents, match bindings and indirect calls remain incomplete. No arena lowering changes or benchmark measurements. Tests deferred.
