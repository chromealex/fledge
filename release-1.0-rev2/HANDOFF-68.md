# Rev2 handoff 68

Extend pre-check contract mutation detection with flow-insensitive name alias closure through declarations and assignments. Detect field/index writes through discovered aliases; retain existing function-return checks. Shadowed names and branch unions may cause extra checks. Calls, aggregate aliasing, match bindings and local invariant objects remain incomplete. No new syntax or release default changes. Tests deferred.
