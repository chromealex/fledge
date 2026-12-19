# Rev2 handoff 70

Exempt resolved Len/Abs/Min/Max/Hash builtin calls from potential mutation classification. Unresolved names and user functions remain conservative. Since lowering runs before type checking, ordinary source calls may not yet be resolved and this optimization may have no effect on them. Post-resolution integration remains necessary. No measured improvement; tests deferred.
