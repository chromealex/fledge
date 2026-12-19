# Rev2 handoff 69

Treat direct and indirect calls receiving discovered parameter aliases as potential mutations before name/type resolution. Reuse existing return-boundary invariant checks. This is conservative call-site detection, not a precise interprocedural purity proof. Read-only calls may trigger extra checks. Cross-module invariant lookup and aggregate aliasing remain incomplete. Tests and performance measurements deferred.
